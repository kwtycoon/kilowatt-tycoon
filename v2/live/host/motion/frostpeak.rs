//! Same host, legs and jacket as the forecourt. The left sleeve gains
//! an elbow for this shot. Exchange the cup and case for gripping hands.
use super::*;
use crate::live::frostpeak::takeoff::{self, CUT, Take, ramp};
use std::f32::consts::PI;
mod gesture;
mod wardrobe;
pub(super) use wardrobe::dress;

pub(super) const LEFT: Vec3 = vec3(0.074, -0.273, 0.021);

#[derive(Component)]
pub(super) struct Winter {
    forearm: Entity,
    hands: [Entity; 2],
    gloves: [wardrobe::glove::Glove; 2],
    flaps: [Entity; 2],
    frost: Entity,
    cap_snow: Entity,
}

pub(super) fn install(app: &mut App) {
    app.add_systems(
        PostUpdate,
        act.after(super::perform)
            .in_set(takeoff::Performance)
            .before(TransformSystems::Propagate)
            .run_if(resource_exists::<Take>),
    );
}

fn sit(t: f32) -> body::Body {
    let mut pose = body::Body::default();
    let wind = ramp(t, CUT, CUT + 0.321);
    let d = takeoff::distance(t);
    let pitch = 0.281 + 0.216 * wind + 0.014 * (d * 2.3).sin();
    let bank = 0.054 * (d * 0.321).sin();
    pose.pelvis.translation = vec3(0., 0.064 + 0.0031 * (d * 2.319).sin(), -0.312);
    pose.chest = Quat::from_euler(EulerRot::ZXY, bank, pitch, 0.);
    pose.head = Quat::from_euler(
        EulerRot::YXZ,
        0.413 * (1. - wind) + 0.09 - 0.11 * (d * 0.36).sin(),
        -pitch + 0.011 + 0.048 * wind,
        -0.056 - 0.066 * wind,
    );
    for (i, leg) in body::legs(Mallard).into_iter().enumerate() {
        let side = leg.hip.x.signum();
        let sole = vec3(0.268 * side, 0.307, -0.198);
        let q = Quat::from_rotation_y(0.057 * side - leg.yaw);
        let shoe = Transform::from_translation(sole - q * leg.sole).with_rotation(q);
        pose.bones[i] = body::solve_towards(leg, pose.pelvis, shoe, 1., 0.734);
        pose.feet[i] = shoe;
    }
    pose
}

fn wave(t: f32) -> f32 {
    ramp(t, 23.128, 23.891) - ramp(t, 24.941, 25.206)
}

fn stand(t: f32) -> body::Body {
    if t < 19. {
        let tour = t >= 16.;
        let open = ramp(t, 3.775, 4.429) - ramp(t, 5.486, 6.46);
        let bounce = (t * 4.028).sin();
        let shrug = ramp(t, 2.04, 2.788) - ramp(t, 2.854, 3.724);
        let mut pose =
            body::Cycle::rehearsal(Mallard, t, if tour { takeoff::walk(t) } else { (0., 0.) });
        let advertise = ramp(t, 3.784, 4.217) - ramp(t, 4.24, 4.819);
        let cold = ramp(t, 1.497, 2.147) - ramp(t, 2.357, 2.906);
        let call = ramp(t, 18.717, 19.104);
        let gaze = if tour {
            -1.868 + 1.248 * ramp(t, 18.036, 18.87)
        } else {
            -0.046 - 0.187 * cold
        };
        let tilt = if tour {
            -0.295 * call
        } else {
            0.084 * cold - 0.127 * advertise
        };
        let shift = gaze * 0.35;
        pose.chest *= Quat::from_euler(
            EulerRot::YXZ,
            shift,
            0.021 + 0.041 * cold - 0.065 * open + 0.051 * shrug,
            0.021 * bounce,
        );
        pose.head = Quat::from_euler(
            EulerRot::YXZ,
            gaze - shift + 0.046 * (t * 1.75).sin(),
            tilt + 0.019 * bounce + 0.031 * shrug - 0.046,
            0.071 * open - 0.069 * cold,
        );
        return pose;
    }
    let mut pose = body::Body::default();
    let surprise = ramp(t, 25., 25.121) - ramp(t, 25.29, 25.671);
    let settle = ramp(t, 25.12, 25.827);
    let looking = 1. - ramp(t, 25.167, 25.657);
    let nod = (ramp(t, 25.926, 26.166) - ramp(t, 26.21, 26.533)) * 0.037;
    pose.pelvis.translation.y = -0.19 * surprise - 0.036 * settle;
    pose.chest = Quat::from_rotation_x(0.013 + 0.009 * (t * 4.).sin() + 0.15 * surprise);
    pose.head = Quat::from_euler(
        EulerRot::YXZ,
        0.066 + (-0.274 + 0.399 * ramp(t, 23., 24.84)) * looking,
        -0.376 * looking + 0.374 * surprise + nod - 0.052,
        -0.066 * looking + 0.139 * surprise,
    );
    pose
}

/// In the model's +Z-facing coordinates. The actual machine faces -Z.
/// Mirror both handle pivots back through the rider's half turn.
fn hand(t: f32, s: f32) -> Transform {
    let q = Quat::from_rotation_y(takeoff::steer(t));
    let at = vec3(0., 0., 0.397) + q * vec3(0.312 * s, 1.095, -0.156);
    Transform::from_translation(at).with_rotation(q * Quat::from_rotation_y(-0.222 * s))
}

fn arms(rig: &Rig, wardrobe: &Winter, t: f32, joints: &mut Joints) {
    let chest = joints
        .get(rig.base)
        .unwrap()
        .mul_transform(*joints.get(rig.chest).unwrap());
    for (i, s) in [-1., 1.].into_iter().enumerate() {
        let id = rig.arms[i];
        let shoulder = joints.get(id).unwrap().translation;
        let elbow = if i == 0 { body::elbow(Mallard) } else { LEFT };
        let wrist = rig.wrists[i].unwrap().1;
        let arm = release::Limb {
            shoulder: Vec3::ZERO,
            elbow,
            wrist,
        };
        let shoulder = chest.transform_point(shoulder);
        let (upper, lower) = if t < CUT {
            let motion = gesture::play(t, s, arm, shoulder, chest.rotation);
            wardrobe::glove::perform(&wardrobe.gloves[i], motion.wrist, motion.curl, joints);
            (motion.upper, motion.lower)
        } else {
            let palm = hand(t, s);
            let goal = palm.transform_point(vec3(0., -0.002, -0.078));
            let [a, b] = arm.solve_toward(shoulder, goal, vec3(s * 0.52, -0.66, -0.91));
            *joints.get_mut(wardrobe.hands[i]).unwrap() = palm;
            (a.rotation, b.rotation)
        };
        let pivot = if i == 0 {
            rig.forearm.unwrap()
        } else {
            wardrobe.forearm
        };
        joints.get_mut(id).unwrap().rotation = chest.rotation.inverse() * upper;
        *joints.get_mut(pivot).unwrap() = body::pivot(elbow, upper.inverse() * lower);
    }
}

fn act(
    take: Res<Take>,
    mut actors: Query<(&Rig, &Winter, &mut Transform), With<Host>>,
    mut joints: Joints,
    mut visible: Query<&mut Visibility>,
    bills: Query<(Entity, &ChildOf), With<crate::live::operators::LowerBill>>,
) {
    if !take.ready() {
        return;
    }
    let Ok((rig, winter, mut pos)) = actors.single_mut() else {
        return;
    };
    let t = take.time;
    let ride = t >= CUT;
    let pose = if ride { sit(t) } else { stand(t) };
    *pos = if ride {
        takeoff::chassis(t)
            .0
            .mul_transform(Transform::from_rotation(Quat::from_rotation_y(PI)))
    } else {
        takeoff::presenter(t)
    };
    // Replace every rotation after the operator's idle posture. This
    // makes playback independent of the lobby greeting and paused time.
    joints.get_mut(rig.chest).unwrap().rotation = Quat::IDENTITY;
    joints.get_mut(rig.head).unwrap().rotation = Quat::IDENTITY;
    rig.act(Mallard, &pose, &mut joints);
    for (bill, parent) in &bills {
        if parent.parent() == rig.head {
            *joints.get_mut(bill).unwrap() = body::pivot(
                vec3(-0.015, 0.128, 0.1),
                Quat::from_rotation_x(0.219 * take.bill()),
            );
        }
    }
    arms(rig, winter, t, &mut joints);
    for (grip, glove) in winter.hands.iter().zip(&winter.gloves) {
        *visible.get_mut(*grip).unwrap() = if ride {
            Visibility::Inherited
        } else {
            Visibility::Hidden
        };
        *visible.get_mut(glove.root).unwrap() = if ride {
            Visibility::Hidden
        } else {
            Visibility::Inherited
        };
    }
    for (hand, _) in rig.wrists.into_iter().flatten() {
        *visible.get_mut(hand).unwrap() = Visibility::Hidden;
    }
    for &(shadow, _) in &rig.shadows {
        *visible.get_mut(shadow).unwrap() = if ride {
            Visibility::Hidden
        } else {
            Visibility::Inherited
        };
    }
    *visible.get_mut(winter.frost).unwrap() = if t < 25. || ride {
        Visibility::Inherited
    } else {
        Visibility::Hidden
    };
    *visible.get_mut(winter.cap_snow).unwrap() = if (25.04..CUT).contains(&t) {
        Visibility::Inherited
    } else {
        Visibility::Hidden
    };
    for (i, flap) in winter.flaps.iter().copied().enumerate() {
        let s = if i == 0 { -1. } else { 1. };
        let flutter = (t * 27. + s).sin();
        let w = ramp(t, CUT, CUT + 0.661);
        let shake = ramp(t, 24.98, 25.214) - ramp(t, 25.253, 25.72);
        let pitch = 0.064 + w * (1.233 + 0.107 * flutter) + 0.154 * shake * flutter;
        joints.get_mut(flap).unwrap().rotation = Quat::from_euler(
            EulerRot::ZXY,
            s * (0.083 + 0.193 * w + 0.037 * (t * 3.2).sin()),
            pitch,
            s * 0.086,
        );
    }
}

#[test]
fn shoes_remain_on_the_steps_and_elbows_reach_the_bars() {
    for f in 0..58 {
        let t = CUT + f as f32 / 30.;
        let pose = sit(t);
        for (i, leg) in body::legs(Mallard).into_iter().enumerate() {
            let boot = pose.feet[i];
            let [upper, lower] = pose.bones[i];
            let sole = boot.transform_point(leg.sole);
            assert!((sole.y - 0.307).abs() < 0.001 && (0.19..0.323).contains(&sole.x.abs()));
            assert!(
                upper
                    .transform_point(leg.knee)
                    .distance(lower.transform_point(leg.knee))
                    < 0.001
            );
            assert!(
                lower
                    .transform_point(leg.ankle)
                    .distance(boot.transform_point(leg.ankle))
                    < 0.001
            );
            let s = leg.hip.x.signum();
            let shoulder = pose.pelvis.transform_point(
                vec3(0., 1.012, -0.003) + pose.chest * vec3(0.242 * s, 0.342, -0.001),
            );
            let wrist = hand(t, s).transform_point(vec3(0., -0.002, -0.078));
            let reach = wrist.distance(shoulder);
            assert!(
                reach < if i == 0 { 0.621 } else { 0.536 },
                "frame {f}, needed {reach}"
            );
        }
    }
}
