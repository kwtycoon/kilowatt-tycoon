use super::*;

#[test]
fn locomotion_palettes_wrap_for_all_speeds_and_walking_roles() {
    for role in [
        Role::Technician(TechnicianGender::Male),
        Role::Technician(TechnicianGender::Female),
        Role::Robber(RobberVariant::Pink),
        Role::Robber(RobberVariant::Black),
        Role::Hacker(HackerVariant::Green),
        Role::Hacker(HackerVariant::Purple),
    ] {
        for running in [false, true] {
            let start = gait(role, 0., running).unwrap();
            assert_eq!(start, gait(role, TAU, running).unwrap());
            let span = stride(role, running);
            assert!(if running {
                (2.0..4.3).contains(&span)
            } else {
                (1.25..1.70).contains(&span)
            });
            let mut air = false;
            let mut contact = false;
            for k in 0..97 {
                let sample = gait(role, k as f32 * TAU / 97., running).unwrap();
                assert!(
                    sample
                        .iter()
                        .all(|j| j.is_finite() && j.rotation.is_normalized())
                );
                assert!((0.75..1.20).contains(&sample[0].translation.y));
                let y = outsole(role, &sample)
                    .into_iter()
                    .flatten()
                    .map(|p| p.y)
                    .fold(f32::INFINITY, f32::min);
                assert!(y >= -0.0001);
                air |= y > 0.024;
                contact |= y < 0.002;
                if !running {
                    assert!(y.abs() < 0.0001);
                }
            }
            assert!(contact && air == running);
        }
    }
}

#[test]
fn sidewalk_walk_keeps_each_support_foot_planted_across_the_loop() {
    let skin = Skin {
        bind: sample_bind(),
        joints: [Entity::PLACEHOLDER; N],
        body: Entity::PLACEHOLDER,
    };
    for look in 0..=cast::FIRE {
        let (stride, _) = sidewalk_clip(look);
        assert!((1.25..1.70).contains(&stride));
        let start = pedestrian(look, &skin, 0.);
        assert_eq!(start, pedestrian(look, &skin, stride));
        // Flat-sole intervals, excluding heel strike and toe-off.
        // Right stance spans the seam from frame 24 back to frame 0.
        for (foot, frame) in [(3, 8.), (7, 20.)] {
            let planted = |i: f32| {
                let metres = (frame + i) * stride / WALK_FRAMES as f32;
                let pose = pedestrian(look, &skin, metres);
                assert!(pose.iter().all(Transform::is_finite));
                pose[foot].translation + Vec3::Z * metres
            };
            let anchor = planted(0.);
            for i in 1..=28 {
                assert!(
                    anchor.distance(planted(i as f32 * 0.25)) < 0.0005,
                    "sliding sole on {look}"
                );
            }
        }
    }
}

#[test]
fn hinge_respects_unequal_lengths_and_bend_plane() {
    let a = vec3(0.1, 0.91, 0.);
    let b = vec3(0.12, 0.24, 0.22);
    let k = hinge(a, b, Vec3::Z, 0.4, 0.35);
    assert!((a.distance(k) - 0.4).abs() < 1e-5);
    assert!((b.distance(k) - 0.35).abs() < 1e-5);
    assert!(k.z > 0.15);
}
fn sample_bind() -> [Vec3; N] {
    let mut bind = [Vec3::ZERO; N];
    bind[0] = vec3(0., 0.98, 0.);
    bind[17] = vec3(0., 1.505, -0.025);
    for (s, leg, arm) in [(1., 1, 13), (-1., 5, 21)] {
        bind[leg] = vec3(0.1 * s, 0.89, 0.);
        bind[leg + 1] = vec3(0.14 * s, 0.51, 0.07);
        bind[leg + 2] = vec3(0.16 * s, 0.15, 0.04);
        bind[arm] = vec3(0.2 * s, 1.38, -0.02);
        bind[arm + 1] = vec3(0.31 * s, 1.15, -0.03);
        bind[arm + 2] = vec3(0.48 * s, 0.95, 0.01);
        let k = if s > 0. { 24 } else { 26 };
        bind[k] = bind[arm + 2] + vec3(0.044 * s, -0.105, 0.015);
        bind[k + 1] = bind[k] + vec3(0.01 * s, -0.047, -0.02);
    }
    bind
}

#[test]
fn drinking_keeps_the_lid_at_the_mouth_and_the_hand_on_the_sleeve() {
    let bind = sample_bind();
    for variant in (0..cast::DRIVERS).filter(|&i| !Role::Customer(i).phone()) {
        let role = Role::Customer(variant);
        let mut motion = Motion::new(Vec3::ZERO, 0.);
        let start = 0.39 + 0.11 * f32::from(variant);
        motion.time = start;
        let mut old = motion.solve(role, &bind).prop.translation;
        for frame in 0..=130 {
            let elapsed = frame as f32 / 60.;
            motion.time = start + elapsed;
            let pose = motion.solve(role, &bind);
            let palm = pose.joints[26].translation;
            assert!(palm.distance(pose.prop.transform_point(vec3(-0.059, -0.006, 0.019))) < 0.001);
            assert!(
                old.distance(pose.prop.translation) < 0.024,
                "customer {variant} frame {frame}"
            );
            if (0.76..1.27).contains(&elapsed) {
                let lips = pose.joints[17].transform_point(lips(role));
                let rim = pose.prop.transform_point(vec3(0., 0.087, -0.042));
                assert!(lips.distance(rim) < 0.001);
            }
            old = pose.prop.translation;
        }
    }
}

#[test]
fn glancing_up_from_the_tablet_keeps_both_hands_on_its_edges() {
    let bind = sample_bind();
    let mut motion = Motion::new(Vec3::ZERO, 0.);
    motion.working = 1.;
    let mut down = Vec3::ZERO;
    for frame in 0..=16 {
        motion.time = frame as f32 * TAU / (64. * 0.89);
        let pose = motion.solve(Role::Hacker(HackerVariant::Green), &bind);
        let head = pose.joints[17];
        let gaze = head.rotation * Vec3::Z;
        if frame == 0 {
            let device = (pose.prop.translation - head.translation).normalize();
            assert!(gaze.dot(device) > 0.9);
            down = gaze;
        } else if frame == 16 {
            assert!(gaze.y > down.y + 0.15);
        }
        for (side, k) in [(1., 24), (-1., 26)] {
            let local =
                pose.prop.rotation.inverse() * (pose.joints[k].translation - pose.prop.translation);
            // Check the 268 × 182 × 16 mm tablet with room for fingers.
            assert!((local.x * side - 0.134).abs() < 0.016);
            assert!(local.y.abs() < 0.091 && local.z.abs() < 0.022);
        }
    }
}

#[test]
fn solve_uses_both_handlebars_and_boot_rest_heights() {
    let bind = sample_bind();
    for vehicle in [VehicleType::Motorcycle, VehicleType::Scooter] {
        let role = Role::Rider(vehicle, cast::BIKE);
        let bike = seat(role).unwrap();
        for angle in [-0.55, -0.27, 0., 0.27, 0.55] {
            let mut motion = Motion::new(Vec3::ZERO, 3.);
            motion.steering = angle;
            let pose = motion.solve(role, &bind);
            for (s, leg, arm) in [(1., 1, 13), (-1., 5, 21)] {
                let k = if arm == 13 { 24 } else { 26 };
                let pivot = Vec3::Z * bike.fork_z;
                let (center, forward, inside) = bike.hand(s, angle);
                let rest = pivot + Quat::from_rotation_y(-angle) * (center - pivot);
                assert!(rest.distance(bike.grip * vec3(s, 1., 1.)) < 1e-4);
                let expected = hands::driving_point(center, forward, inside);
                assert!(pose.joints[k].translation.distance(expected) < 1e-4);
                assert!(pose.joints[k + 1].translation.y < bike.grip.y);
                assert!((pose.joints[leg + 2].translation.y - 0.15 - bike.sole.y).abs() < 1e-4);
            }
            assert!(pose.joints.iter().all(Transform::is_finite));
        }
    }
}
