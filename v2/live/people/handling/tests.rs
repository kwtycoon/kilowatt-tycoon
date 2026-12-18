use super::*;
use std::{fs::File, io::Read, path::Path};
use traffic::access::door;

#[test]
fn both_technicians_support_the_connector_and_touch_the_release_at_every_inlet() {
    use crate::live::handling::{Helper, Rescue, tests::every_installation};
    for model in ["female-mechanic", "construction-worker"] {
        let skin = skin_asset(model);
        every_installation(|kind, variant, p| {
            let root = p.service_stance();
            let motion = Motion::new(root.translation, 0.);
            for t in [1.44, 1.94, 2.58] {
                let r = Rescue {
                    helper: Helper::Technician(Entity::PLACEHOLDER),
                    stance: root,
                    elapsed: t,
                    released: None,
                };
                let mut frame = r.grip(p.sample(p.end, false));
                frame.latch = r.pressure();
                let mut pose = attend(&skin, 0, root, &motion, frame.action);
                hands::articulate(&mut pose.joints, &skin.bind, root, Some(&frame), None);
                let gap = hands::gap(&pose.joints, root, &frame);
                assert!(
                    (gap - 0.009).abs() < 0.001,
                    "{model} on {kind:?} {variant:?} plug {} gap {gap}",
                    p.model
                );
                let (trigger, brace) = if frame.action.left {
                    (LEFT, RIGHT)
                } else {
                    (RIGHT, LEFT)
                };
                finger_contact(
                    root,
                    &pose,
                    trigger,
                    frame.action.grip.unwrap(),
                    charger::handle_radius(p.model),
                );
                finger_contact(
                    root,
                    &pose,
                    brace,
                    frame.action.support.unwrap(),
                    charger::barrel_radius(p.model),
                );
            }
        });
    }
}

// Read the same bind pose and costume choices as the game.
pub(in crate::live::people) fn skin(look: u8) -> Skin {
    skin_asset(cast::FILES[Role::Customer(look).costume().0 as usize])
}

const BODIES: [u8; 14] = [0, 1, 2, 3, 8, 9, 10, 11, 12, 13, 18, 19, 20, cast::FIRE];

pub(super) fn skin_asset(name: &str) -> Skin {
    let mut file =
        File::open(Path::new(env!("CARGO_MANIFEST_DIR")).join(format!("v2/art/people/{name}.glb")))
            .unwrap();
    let mut header = [0; 20];
    file.read_exact(&mut header).unwrap();
    let mut bytes = vec![0; u32::from_le_bytes(header[12..16].try_into().unwrap()) as usize];
    file.read_exact(&mut bytes).unwrap();
    let json: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
    let bind = std::array::from_fn(|j| {
        let node = json["skins"][0]["joints"][j].as_u64().unwrap() as usize;
        let xyz = &json["nodes"][node]["translation"];
        Vec3::from_array(std::array::from_fn(|k| xyz[k].as_f64().unwrap() as f32))
    });
    Skin {
        bind,
        joints: [Entity::PLACEHOLDER; N],
        body: Entity::PLACEHOLDER,
    }
}

pub(super) fn finger_contact(
    root: Transform,
    pose: &Pose,
    hand: Side,
    slot: Transform,
    radius: f32,
) {
    let point = |k: usize| local(slot, root.transform_point(pose.joints[k].translation)).xz();
    let a = point(hand.knuckle);
    let d = point(hand.knuckle + 1) - a;
    // Closest point on the proximal finger segment to the cylinder axis.
    let t = -a.dot(d) / d.length_squared();
    assert!((0.0..1.0).contains(&t));
    let pad = (a + d * t).length() - radius;
    assert!((pad - 0.0105 * root.scale.x).abs() < 0.0001, "pad {pad}");
}

#[test]
fn the_customer_looks_at_the_operator_as_they_turn_away_from_the_holster() {
    use crate::live::handling::tests::plan_for;
    let customer = skin(3);
    let motion = Motion::new(Vec3::ZERO, 0.);
    for reverse in [false, true] {
        let plan = plan_for(VehicleType::Compact, Some(0), 3, 0., reverse);
        let target = plan
            .base
            .transform_point(crate::live::host::guard_post(plan.side))
            + 1.53 * Vec3::Y;
        let start = plan.lift - 0.51;
        let left = local(plan.sample(start, true).root, target).x >= 0.;
        for tick in 10..=28 {
            let beat = tick as f32 / 30.;
            let mut frame = plan.sample(start - beat, true);
            let to = local(frame.root, target).xz().normalize();
            frame.action.signal = Some(Signal {
                target,
                amount: 1.,
                beat,
                wave: 0.,
                urgent: false,
                left,
            });
            let pose = attend(&customer, 3, frame.root, &motion, frame.action);
            let face = (pose.joints[17].rotation * Vec3::Z).xz().normalize();
            if to.y > -0.3 {
                assert!(
                    face.dot(to) > 0.985,
                    "reverse={reverse} t={beat} left={left} looking {face} instead of {to}"
                );
            }
        }
    }
}

#[test]
fn a_sideways_glance_dips_once_and_returns_to_eye_level() {
    let root = placed(vec3(2., 0., 3.), Quat::from_rotation_y(-0.81));
    for look in BODIES {
        let customer = skin(look);
        for side in [LEFT, RIGHT] {
            let target = vec3(side.s * 1.9, customer.bind[17].y, -0.2);
            let forward = |beat| {
                let mut body = Body::new(&customer);
                body.signal(
                    root,
                    Signal {
                        target: root.transform_point(target),
                        amount: 1.,
                        wave: 0.,
                        beat,
                        urgent: false,
                        left: side.s > 0.,
                    },
                );
                for i in [3, 7] {
                    assert_eq!(body.j[i].translation, customer.bind[i]);
                }
                let face = body.j[17].rotation * Vec3::Z;
                assert!(face.xz().normalize().dot(target.xz().normalize()) > 0.999);
                face.y
            };
            assert!(forward(0.24).abs() < 0.001);
            assert!(forward(0.55) < -0.17);
            assert!(forward(1.0).abs() < 0.001);
        }
    }
}

#[test]
fn skipper_braces_both_shoes_and_clears_the_rigid_strain_relief() {
    use crate::live::handling::tests::plan_for;
    use kilowatt_tycoon::resources::marina::Waves;
    let motion = Motion::new(Vec3::ZERO, 0.);
    for look in BODIES {
        let customer = skin(look);
        for model in 1..=5 {
            let mut plan = plan_for(VehicleType::Speedboat, None, model, TAU * 0.5, false);
            for returning in [false, true] {
                if returning {
                    let mut cursor = plan.end;
                    plan.catch_latch(&mut cursor);
                }
                let mut planted = None;
                for tick in 0..=184 {
                    let t = plan.cover + (plan.seat - plan.cover + 0.49) * tick as f32 / 184.;
                    let mut f = plan.sample(t, returning);
                    let hull = Waves {
                        seconds: t + f32::from(look) * 0.81,
                        strength: 1.49,
                    }
                    .hull(plan.body, 0., Vec3::ZERO);
                    plan.follow_hull(&mut f, hull, t);
                    let pose = attend(&customer, look, f.root, &motion, f.action);
                    // Eight weighted tread samples per shoe, measured from
                    // the four customer meshes. Neither shoe can float,
                    // slide with the hull, nor hang off the finger pier.
                    let patches = rig::treads(look, &pose.joints);
                    let start = planted.get_or_insert(patches);
                    for (foot, rest) in patches.iter().zip(start.iter()) {
                        let mut min_y = f32::INFINITY;
                        for (&patch, &p) in foot.iter().zip(rest) {
                            let q = local(plan.body, f.root.transform_point(patch));
                            assert!((1.27..3.11).contains(&q.x), "shoe {look} at {q:?}");
                            assert!(patch.distance(p) < 0.001);
                            min_y = min_y.min(q.y);
                        }
                        assert!(min_y.abs() < 0.006, "sole {look} at {min_y}");
                    }
                    // The flexible cable can be pushed aside. The boot
                    // cannot. Bound its entire length in 5 mm intervals
                    // against the same tapered leg volumes as the lead.
                    let grip = f.plug.transform_point(charger::grip(model).translation);
                    let tail = f.plug.transform_point(charger::tail(model));
                    for first in [1, 5] {
                        let leg = &pose.joints[first..first + 4];
                        for (i, bone) in leg.windows(2).enumerate() {
                            let (wide, thin) = [(0.128, 0.103), (0.103, 0.068), (0.085, 0.083)][i];
                            let a = f.root.transform_point(bone[0].translation);
                            let axis = f.root.transform_point(bone[1].translation) - a;
                            for sample in 0..=34 {
                                let p = grip.lerp(tail, sample as f32 / 34.);
                                let u = (axis.dot(p - a) / axis.length_squared()).clamp(0., 1.);
                                let gap = p.distance(a + axis * u) - (wide + (thin - wide) * u);
                                assert!(
                                    gap > 0.032,
                                    "boot {model}, skin {look}, bone {} at {t}, gap {gap}",
                                    first + i
                                );
                            }
                        }
                    }
                }
            }
        }
    }
}

#[test]
fn fingers_and_helper_hand_hold_the_plug_at_every_height_and_during_carry() {
    let motion = Motion::new(Vec3::ZERO, 0.);
    for look in BODIES {
        let customer = skin(look);
        for model in 1..=5 {
            for left in [true, false] {
                let (main, other) = if left { (LEFT, RIGHT) } else { (RIGHT, LEFT) };
                let root = Transform::from_xyz(-2., 0.013, 8.)
                    .with_rotation(Quat::from_rotation_y(1.765))
                    .with_scale(Vec3::splat(0.967 + 0.018 * f32::from(look % 4)));
                for (height, walk, pitch) in [(0.48, 0., -0.28), (1.04, 1., 0.), (1.22, 0., 0.131)]
                {
                    let plug = placed(
                        root.transform_point(vec3(main.s * 0.073, height + 0.121, 0.54)),
                        root.rotation
                            * Quat::from_rotation_y(TAU * 0.5)
                            * Quat::from_rotation_x(pitch),
                    );
                    let grip = plug.mul_transform(charger::grip(model));
                    let support = plug.mul_transform(charger::brace(model));
                    let sample = Action {
                        grip: Some(grip),
                        support: Some(support),
                        reach: 1.,
                        assist: 1.,
                        model,
                        left,
                        metres: 1.105,
                        walk,
                        gaze: Some(plug.translation),
                        ..default()
                    };
                    for effort in [-1., 0., 1.] {
                        let sample = Action { effort, ..sample };
                        let pose = attend(&customer, look, root, &motion, sample);
                        assert!(pose.joints.iter().all(Transform::is_finite));
                        finger_contact(root, &pose, main, grip, charger::handle_radius(model));
                        finger_contact(root, &pose, other, support, charger::barrel_radius(model));
                        if walk == 0. {
                            for leg in [3, 7] {
                                assert!(
                                    (pose.joints[leg].translation.y - customer.bind[leg].y).abs()
                                        < 1e-5
                                );
                            }
                        }
                    }
                }
            }
        }
    }
}

#[test]
fn free_fingertips_follow_flap_without_releasing_the_other_hand() {
    let motion = Motion::new(Vec3::ZERO, 0.);
    let root = placed(vec3(2., 0., 3.), Quat::from_rotation_y(-0.81));
    for look in BODIES {
        let customer = skin(look);
        for left in [true, false] {
            let (main, free) = if left { (LEFT, RIGHT) } else { (RIGHT, LEFT) };
            let grip = root.mul_transform(placed(
                vec3(main.s * 0.27, 0.92, 0.25),
                Quat::from_rotation_y(TAU * 0.5),
            ));
            for height in [0.54, 0.83, 1.21] {
                let point = root.transform_point(vec3(free.s * 0.13, height, 0.53));
                let pose = attend(
                    &customer,
                    look,
                    root,
                    &motion,
                    Action {
                        grip: Some(grip),
                        reach: 1.,
                        left,
                        model: 4,
                        hatch: Some((point, 1.)),
                        ..default()
                    },
                );
                finger_contact(root, &pose, main, grip, charger::handle_radius(4));
                let pad = pose.joints[free.arm + 2]
                    .transform_point(hands::pointer(&customer.bind, !left));
                assert!(point.distance(root.transform_point(pad)) < 0.0001);
            }
        }
    }
}

#[test]
fn phone_moves_from_pocket_to_reading_pose_while_other_customers_rest() {
    let motion = Motion::new(Vec3::ZERO, 2.1);
    for look in BODIES {
        let customer = skin(look);
        let at = |wait| {
            attend(
                &customer,
                look,
                Transform::IDENTITY,
                &motion,
                Action { wait, ..default() },
            )
        };
        if !Role::Customer(look).phone() {
            assert_eq!(at(1.).prop, Transform::IDENTITY);
            continue;
        }
        let mut last = at(0.28);
        assert!(last.prop.translation.distance(last.joints[5].translation) < 0.06);
        for sample in 29..=100 {
            let pose = at(sample as f32 * 0.01);
            let phone = pose.prop.translation;
            assert!(phone.distance(last.prop.translation) < 0.023);
            assert!(phone.distance(pose.joints[RIGHT.knuckle].translation) < 0.09);
            last = pose;
        }
        let reading = motion.solve(Role::Customer(look), &customer.bind);
        assert_eq!(last.prop, reading.prop);
        assert_eq!(last.joints, reading.joints);
    }
}

#[test]
fn hands_wrap_the_back_of_each_handheld_without_crossing() {
    let mut motion = Motion::new(Vec3::ZERO, 2.1);
    motion.working = 1.;
    for (role, name, width, back) in [
        (Role::Customer(0), "man-in-t-shirt", 0.0385, 0.006),
        (Role::Customer(2), "business-woman", 0.0385, 0.006),
        (
            Role::Hacker(HackerVariant::Green),
            "hoodie-teen",
            0.134,
            0.008,
        ),
        (
            Role::Technician(TechnicianGender::Female),
            "female-mechanic",
            0.052,
            0.031,
        ),
        (
            Role::Technician(TechnicianGender::Male),
            "construction-worker",
            0.052,
            0.031,
        ),
    ] {
        let cast = skin_asset(name);
        let pose = motion.solve(role, &cast.bind);
        for side in [LEFT, RIGHT] {
            if side.s > 0. && matches!(role, Role::Technician(_)) {
                continue;
            }
            let knuckle = relative(pose.prop, pose.joints[side.knuckle]).translation;
            let finger = relative(pose.prop, pose.joints[side.knuckle + 1]).translation;
            assert!((0.005..0.017).contains(&(side.s * knuckle.x - width)));
            assert!(finger.x.abs() < width);
            assert!(
                (0.006..0.017).contains(&(finger.z - back)),
                "{name} {finger}"
            );
        }
        if matches!(role, Role::Customer(_)) {
            assert!(
                pose.joints[25]
                    .translation
                    .distance(pose.joints[27].translation)
                    > 0.051
            );
        }
    }
}

#[test]
fn idle_gestures_keep_both_shoes_fixed_and_rider_hands_free() {
    for look in 0..cast::DRIVERS {
        let customer = skin(look);
        for helmet in [true, false] {
            if helmet && !matches!(look, 0 | 5) {
                continue;
            }
            let mut motion = Motion::new(Vec3::ZERO, 0.);
            motion.helmet = helmet;
            let mut x = f32::INFINITY;
            let mut max_x = f32::NEG_INFINITY;
            let mut last = None::<Vec3>;
            for k in 0..=285 {
                motion.time = k as f32 * 0.05;
                let pose = attend(
                    &customer,
                    look,
                    Transform::IDENTITY,
                    &motion,
                    Action {
                        wait: 1.,
                        ..default()
                    },
                );
                let hip = pose.joints[0].translation;
                x = x.min(hip.x);
                max_x = max_x.max(hip.x);
                if helmet {
                    assert_eq!(pose.prop, Transform::IDENTITY);
                }
                if let Some(p) = last {
                    assert!(hip.distance(p) < 0.034);
                }
                last = Some(hip);
                for i in [3, 7] {
                    let expected =
                        customer.bind[i] + vec3(-0.024, 0., 0.066) * if i == 3 { 1. } else { -1. };
                    assert!(pose.joints[i].translation.distance(expected) < 0.0001);
                }
                assert!(pose.joints.iter().all(Transform::is_finite));
            }
            assert!(max_x - x > 0.075);
        }
    }
}

#[test]
fn boarding_preserves_driving_pose_and_boot_contact_on_steps() {
    use VehicleType::*;
    let motion = Motion::new(Vec3::ZERO, 0.);
    let id = Entity::PLACEHOLDER;
    for look in BODIES {
        let customer = skin(look);
        for kind in [
            Compact, Sedan, Crossover, Suv, Pickup, Semi, Tractor, Firetruck, Bus, Motorcycle,
            Scooter, Snowmobile, Speedboat, CamperVan,
        ] {
            let variant = traffic::passenger(kind, id);
            let body = Transform::from_xyz(9., 0., 6.)
                .with_rotation(Quat::from_rotation_y(1.4))
                .with_scale(Vec3::splat(if variant.is_some() { 0.83 } else { 1. }));
            let door = door(kind, variant);
            let stand = placed(
                body.transform_point(door.ground),
                body.rotation * Quat::from_rotation_y(-door.ground.x.signum() * TAU * 0.25),
            );
            let at = |t| board(&customer, look, kind, id, body, stand, t, &motion);
            let (root, pose) = at(0.);
            let mut start = Motion::new(root.translation, motion.time);
            let role = if let Some((seat, controls)) = cabin::driver(kind, id, body, look) {
                assert_eq!(root, seat);
                start.cabin = Some(controls);
                Role::Cabin(look)
            } else {
                Role::Rider(kind, look)
            };
            assert_eq!(pose.joints, start.solve(role, &customer.bind).joints);
            let (root, pose) = at(1.);
            assert_eq!(stand, root);
            assert_eq!(
                pose.joints,
                attend(&customer, look, stand, &motion, default()).joints
            );
            for frame in 1..100 {
                let (root, pose) = at(frame as f32 / 100.);
                assert!(
                    root.is_finite() && pose.joints.iter().all(Transform::is_finite),
                    "{kind:?} {frame}"
                );
            }
            if let Some(step) = door.step {
                let (root, pose) = at(if kind == Bus { 0.734 } else { 0.60 });
                let sole =
                    root.transform_point(pose.joints[3].translation - Vec3::Y * customer.bind[3].y);
                assert!(
                    sole.distance(body.transform_point(step)) < 0.0001,
                    "step {kind:?}"
                );
            }
            if kind == Speedboat {
                for (t, j) in [(0.33, 7), (0.61, 3)] {
                    let (root, pose) = at(t);
                    let sole = |j: usize| {
                        local(
                            body,
                            root.transform_point(
                                pose.joints[j].translation - Vec3::Y * customer.bind[j].y,
                            ),
                        )
                    };
                    let tread = door.sill - if j == 3 { Vec3::X * 0.058 } else { Vec3::ZERO };
                    assert!(
                        sole(j).distance(tread) < 0.0001,
                        "off gunwale {t} {:?}",
                        sole(j)
                    );
                    if j == 3 {
                        assert!(
                            sole(7).x > 1.27 && sole(7).y.abs() < 0.001,
                            "off finger {t} {:?}",
                            sole(7)
                        );
                    }
                }
            }
            if kind == Motorcycle {
                let (root, pose) = at(0.489);
                let boot =
                    root.transform_point(pose.joints[7].translation - Vec3::Y * customer.bind[7].y);
                assert!(local(body, boot).y > door.seat.y + 0.16);
            }
        }
    }
    assert_eq!(door_open(Sedan, 0.), 0.);
    assert_eq!(door_open(Sedan, 0.5), 1.);
    assert_eq!(door_open(Sedan, 1.), 0.);
}

#[test]
fn flat_shoes_hold_world_positions_on_curves_and_lateral_steps() {
    let motion = Motion::new(Vec3::ZERO, 0.);
    let frame = |m: f32| {
        let yaw = m / 0.55;
        placed(
            vec3(0.55 * (1. - yaw.cos()), 0., 0.55 * yaw.sin()),
            Quat::from_rotation_y(yaw),
        )
    };
    for look in BODIES {
        let customer = skin(look);
        let (stride, _) = rig::sidewalk_clip(look);
        // Heel strike can fall between authored samples. Check the actual
        // outsole patches after solving a two-handed loaded walk on a bend.
        for sample in 0..200 {
            let metres = sample as f32 * stride / 200.;
            let root = frame(metres);
            let plug = root.mul_transform(placed(
                vec3(0.04, 1.16, 0.56),
                Quat::from_rotation_y(TAU * 0.5),
            ));
            let pose = attend(
                &customer,
                look,
                root,
                &motion,
                Action {
                    metres,
                    walk: 1.,
                    neighbors: Some([frame(metres - 0.36), frame(metres + 0.36)]),
                    grip: Some(plug.mul_transform(charger::grip(4))),
                    support: Some(plug.mul_transform(charger::brace(4))),
                    reach: 1.,
                    assist: 1.,
                    model: 4,
                    ..default()
                },
            );
            let [left, right] = rig::sole_centers(Role::Customer(look), &pose.joints);
            assert!(
                left.y.min(right.y).abs() < 0.0001,
                "outsole {look} at {sample}"
            );
        }
        for (foot, start) in [(3, 8), (7, 20)] {
            let forward = |sample: i32, exact: bool| {
                let metres = sample as f32 * stride / 25.;
                let root = frame(metres);
                let action = Action {
                    metres,
                    walk: 1.,
                    neighbors: Some([frame(metres - 0.36), frame(metres + 0.36)]),
                    ..default()
                };
                let pose = visit(
                    &customer,
                    look,
                    root,
                    &motion,
                    action,
                    |m| exact.then(|| (frame(m), 1., m)),
                    |_| 0.,
                );
                root.transform_point(pose.joints[foot].translation)
            };
            for exact in [true, false] {
                let fixed = forward(start, exact);
                for sample in start + 1..=start + 7 {
                    assert!(
                        forward(sample, exact).distance(fixed) < 0.009,
                        "stance of {look} at {sample}, exact path = {exact}"
                    );
                }
            }
        }
        let from = Transform::IDENTITY;
        let to = placed(vec3(0.67, 0., -0.074), Quat::from_rotation_y(-0.78));
        let step = |t: f32| {
            let root = blend(from, to, t);
            let action = Action {
                shuffle: Some((from, to, t)),
                ..default()
            };
            let pose = attend(&customer, look, root, &motion, action);
            [3, 7].map(|i| root.transform_point(pose.joints[i].translation))
        };
        let [left, right] = step(0.5);
        for n in 0..40 {
            let t = n as f32 / 80.;
            assert!(step(t)[1].distance(right) < 0.0001);
            assert!(step(t + 0.5)[0].distance(left) < 0.0001);
        }
    }
}

#[test]
fn a_crouching_rider_supports_the_free_palm_on_the_bent_knee() {
    let motion = Motion::new(Vec3::ZERO, 0.);
    for look in BODIES {
        let customer = skin(look);
        for left in [true, false] {
            let (main, free) = if left { (LEFT, RIGHT) } else { (RIGHT, LEFT) };
            for vehicle in [VehicleType::Scooter, VehicleType::Motorcycle] {
                let inlet = traffic::access::inlet(vehicle, None);
                let pitch = -(inlet.rotation * Vec3::Z).y.asin();
                let plug = charger::seated(placed(
                    vec3(main.s * 0.087, inlet.translation.y, 0.545),
                    Quat::from_rotation_y(TAU * 0.5) * Quat::from_rotation_x(pitch),
                ));
                let grip = plug.mul_transform(charger::grip(1));
                let sample = Action {
                    grip: Some(grip),
                    reach: 1.,
                    model: 1,
                    left,
                    gaze: Some(plug.translation),
                    ..default()
                };
                for effort in [-1., 0., 1.] {
                    let action = Action { effort, ..sample };
                    let pose = attend(&customer, look, Transform::IDENTITY, &motion, action);
                    finger_contact(
                        Transform::IDENTITY,
                        &pose,
                        main,
                        grip,
                        charger::handle_radius(1),
                    );
                    let pad = pose.joints[free.knuckle].translation
                        - pose.joints[free.leg + 1].translation;
                    assert!(
                        (0.07..0.107).contains(&pad.y) && pad.xz().length() < 0.04,
                        "unbraced hand of {look} on {vehicle:?} knee {left} at {pad:?}"
                    );
                }
            }
        }
    }
}

#[test]
fn independent_shoes_step_between_pavement_and_the_raised_island() {
    let motion = Motion::new(Vec3::ZERO, 0.);
    for look in BODIES {
        let customer = skin(look);
        for reverse in [true, false] {
            let frame = |m: f32| {
                let z = if reverse { 3. - m } else { m };
                let h = 0.055 * ease(z, 1.40, 1.65);
                let rot = if reverse { TAU * 0.5 } else { 0. };
                placed(vec3(0., h, z), Quat::from_rotation_y(rot))
            };
            let floor = |p: Vec3| if p.z > 1.51 { 0.055 } else { 0. };
            for k in 0..=180 {
                let metres = 0.6 + k as f32 * 0.01;
                let root = frame(metres);
                let pose = visit(
                    &customer,
                    look,
                    root,
                    &motion,
                    Action {
                        metres,
                        walk: 1.,
                        ..default()
                    },
                    |m| Some((frame(m), 1., m)),
                    floor,
                );
                let clearance = rig::treads(look, &pose.joints)
                    .into_iter()
                    .flatten()
                    .map(|point| {
                        let p = root.transform_point(point);
                        p.y - floor(p)
                    })
                    .fold(f32::INFINITY, f32::min);
                assert!(
                    clearance.abs() < 0.0001,
                    "shoe {look} at {metres}: {clearance}"
                );
            }
        }
    }
}

#[test]
fn both_thumbs_follow_the_rocker_and_brace_the_barrel_without_folding() {
    use crate::live::handling::tests::plan_for;
    let motion = Motion::new(Vec3::ZERO, 0.);
    for look in BODIES {
        let customer = skin(look);
        for model in 1..=5 {
            let plan = plan_for(VehicleType::Compact, Some(0), model, 1.17, false);
            for left in [true, false] {
                for scale in [0.958, 1., 1.035] {
                    let mut f = plan.sample(plan.align + 0.22, false);
                    f.root.scale = Vec3::splat(scale);
                    f.action.left = left;
                    let pose = attend(&customer, look, f.root, &motion, f.action);
                    for k in 0..=20 {
                        f.latch = k as f32 / 20.;
                        hands::check_press(look, &customer.bind, &pose, f.root, &f);
                    }
                }
            }
        }
    }
}

pub(super) mod surface;

#[test]
fn quarry_operators_use_each_rung_and_keep_one_boot_planted() {
    let motion = Motion::new(Vec3::ZERO, 0.);
    let id = Entity::PLACEHOLDER;
    for look in [cast::FITTER, cast::FOREMAN, 12, 17, 5, 0, 4, 1] {
        let customer = skin(look);
        for kind in VehicleType::QUARRY_FLEET {
            let frame = traffic::quarry::ladder(kind);
            let body = Transform::from_xyz(9., 0., 6.).with_rotation(Quat::from_rotation_y(1.4));
            let d = door(kind, None);
            let stand = placed(
                body.transform_point(d.ground),
                body.rotation * Quat::from_rotation_y(TAU * 0.25),
            );
            let mut touched = vec![false; frame.rungs + 2];
            let mut before = None;
            for tick in 0..=240 {
                let t = tick as f32 / 240.;
                let (root, pose) = board(&customer, look, kind, id, body, stand, t, &motion);
                assert!(root.is_finite() && pose.joints.iter().all(Transform::is_finite));
                let centre = local(body, root.transform_point(pose.joints[0].translation));
                if let Some(last) = before {
                    assert!(
                        centre.distance(last) < 0.079,
                        "pelvis jump {kind:?} look {look} t={t}"
                    );
                }
                before = Some(centre);
                if t < 0.326 {
                    continue;
                }
                let mut planted = false;
                for ankle in [3, 7] {
                    let foot = local(
                        body,
                        root.transform_point(
                            pose.joints[ankle].translation - Vec3::Y * customer.bind[ankle].y,
                        ),
                    );
                    assert!(foot.y >= -0.001);
                    for (rung, hit) in touched.iter_mut().enumerate() {
                        let delta = foot - frame.tread(rung);
                        if delta.y.abs() < 0.0001
                            && (rung == 0 || (delta.x.abs() < 0.111 && delta.z.abs() < 0.303))
                        {
                            planted = true;
                            *hit = true;
                        }
                    }
                }
                assert!(planted, "missed rung {kind:?} look {look} at {t}");
            }
            assert!(touched.iter().all(|hit| *hit), "{kind:?} {touched:?}");
            assert_eq!(door_open(kind, 0.22), 1.);
            assert_eq!(door_open(kind, 0.57), 0.);
        }
    }
}

#[test]
fn snowmobile_helmets_clear_the_windshield_and_bars_at_the_inlet() {
    use crate::live::handling::tests::every_installation;
    let sled = VehicleType::Snowmobile;
    for look in cast::BIKE..cast::BIKE + cast::KITS {
        let person = skin(look);
        let role = Role::Rider(sled, look);
        let mut gap = f32::MAX;
        let mut mark = (0, 0., Vec3::ZERO);
        every_installation(|kind, _, p| {
            if kind != sled {
                return;
            }
            for i in 0..=37 {
                let t = p.cover + (p.seat + 0.61 - p.cover) * i as f32 / 37.;
                let f = p.sample(t, false);
                let motion = Motion::new(f.root.translation, t);
                let pose = attend(&person, look, f.root, &motion, f.action);
                let helmet = f.root.mul_transform(helmet_fit(role, pose.joints[17]));
                // A fitted shell around the ears and visor. Test in chassis
                // coordinates so the same guard works on either row.
                let skull = local(p.body, helmet.transform_point(vec3(0., 0.121, 0.084)));
                for (center, half) in [
                    (vec3(-0.344, 1.092, -0.315), vec3(0.108, 0.052, 0.048)),
                    (vec3(0., 1.15, -0.532), vec3(0.188, 0.101, 0.069)),
                ] {
                    let space = ((skull - center).abs() - half).max(Vec3::ZERO).length();
                    if space < gap {
                        gap = space;
                        mark = (p.model, t, skull);
                    }
                }
            }
        });
        assert!(
            gap > 0.176,
            "helmet intersects controls for rider {look}, centre clearance {gap} at {mark:?}"
        );
    }
}
