//! Both the left wrist and the damaged reel sample this one connector.
//! The other hand keeps the grinder through the hand-off and the run.
use super::*;
use crate::live::bay;

#[derive(Clone, Copy)]
pub(in crate::live::people) struct Take {
    model: usize,
    elapsed: f32,
    plug: Transform,
}

impl Target {
    pub(in crate::live::people) fn depart(
        self,
        pose: &mut Motion,
        role: Role,
        pos: Vec3,
        exit: Vec3,
        t: f32,
        time: f32,
    ) -> Transform {
        let base = self.base;
        let start = base.rotation.inverse() * (-self.face * self.radius);
        let step = ease(t, 0.24, 0.74) - ease(t, 1.02, StolenCable::PICKUP);
        let at = start.lerp(vec3(start.x.min(0.956), 0., 0.063), step);
        let (along, tangent) = lead::departure(
            self.model,
            start.xz(),
            (base.rotation.inverse() * (exit - self.center)).xz(),
            (pos - self.center).xz().length(),
        );
        pose.work_face = None;
        if t <= StolenCable::PICKUP {
            let face = self
                .face
                .lerp(base.rotation * vec3(-0.79, 0., -0.613), step);
            let here = self.center + base.rotation * at;
            let dt = (time - pose.time).clamp(0., 0.25);
            pose.stride += here.distance(pose.position) * TAU / rig::stride(role, false);
            pose.walking += (0.46 * (step * TAU * 0.5).sin() - pose.walking) * (dt * 15.).min(1.);
            pose.position = here;
            let forward = base.rotation * vec3(tangent.x, 0., tangent.y);
            let turn = face.cross(forward).y.atan2(face.dot(forward));
            pose.yaw = face.x.atan2(face.z) + turn * ease(t, 1.13, 1.54);
            pose.time = time;
            pose.rush = 0.;
            pose.working = 1. - ease(t, 0.20, 0.57);
        } else {
            let p = vec3(along.x, 0., along.y);
            pose.update(role, self.center + base.rotation * p, None, false, 0., time);
        }
        let ground = bay::floor((base.rotation.inverse() * (pose.position - self.center)).xz());
        placed(
            pose.position + ground * Vec3::Y,
            Quat::from_rotation_y(pose.yaw),
        )
    }

    pub(in crate::live::people) fn take(self, root: Transform, motion: &Motion, t: f32) -> Take {
        let model = self.model;
        let mut seat = self.base.mul_transform(charger::holster(model, 1.));
        // Draw straight out of the socket before bringing the load to
        // the outside of the thigh. Rotate about the palm, not the nose.
        seat.translation += seat.rotation * Vec3::Z * (0.144 * ease(t, 0.80, 1.02));
        let seat = relative(root, seat);
        let grip = charger::grip(model).translation;
        let swing = motion.stride.sin() * motion.walking;
        let lift = ease(t, 1., 1.46);
        let hand = seat.transform_point(grip).lerp(
            vec3(
                0.424 + 0.027 * swing,
                0.965 + 0.061 * swing,
                0.238 + 0.097 * swing,
            ),
            lift,
        ) + Vec3::Y * (0.368 * lift * (1. - lift));
        let carry = Quat::from_rotation_y(-2.88 + 0.046 * swing)
            * Quat::from_rotation_x(0.16 - 0.13 * swing)
            * Quat::from_rotation_z(-0.14);
        let turn = seat.rotation.slerp(carry, lift);
        Take {
            model,
            elapsed: t,
            plug: placed(hand - turn * grip, turn),
        }
    }
}

impl Take {
    pub(super) fn transfer(
        self,
        handle: Transform,
        assist: f32,
        edge: Vec3,
        lift: f32,
    ) -> (Transform, f32, f32, Vec3, f32) {
        let t = self.elapsed;
        let reach = ease(t, 0.23, 0.76);
        let slot = self.plug.mul_transform(charger::grip(self.model));
        let mut hand = blend(handle, slot, reach);
        hand.translation += vec3(0.065, 0.13, -0.13) * (4. * reach * (1. - reach));
        let curl = assist * (1. - ease(t, 0.18, 0.31)) + ease(t, 0.66, 0.79);
        // Keep following the wrist through the reach, while the fingers
        // open independently and then close over the connector.
        let attention = ease(t, 0.18, 0.47);
        let focus = edge.lerp(slot.translation, attention);
        let lean = lift.lerp(1. - ease(t, 0.94, 1.46), attention);
        let radius = FRONT_R.lerp(charger::handle_radius(self.model), reach);
        (hand, radius, curl, focus, lean)
    }

    pub(in crate::live::people) fn deployment(
        self,
        root: Transform,
        legs: [[Vec3; 4]; 2],
    ) -> lead::Deployment {
        lead::Deployment {
            plug: root.mul_transform(self.plug),
            actor: Some(root.translation),
            legs: Some(legs),
            latch: ease(self.elapsed, 0.74, 0.82) - ease(self.elapsed, 0.965, 1.06),
            side: 1.,
            vehicle: None,
            engaged: false,
            indicator: 0,
            pull: 0.,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::super::tests::{finger_contact, skin_asset};
    use super::*;

    #[test]
    fn both_thieves_hold_the_original_plug_and_keep_the_grinder() {
        for (role, name) in [
            (Role::Robber(RobberVariant::Black), "hiker"),
            (Role::Robber(RobberVariant::Pink), "jungle-explorer"),
        ] {
            let skin = skin_asset(name);
            for model in 1..=5 {
                let base = placed(vec3(4., bay::DECK, 14.), Quat::from_rotation_y(TAU / 4.));
                let mut goal = Target::new(base, model);
                let exit = base.transform_point(vec3(21., 0., 40.));
                let start = goal.center - goal.face * goal.radius;
                let mut motion = Motion::new(start, 0.);
                let mut last = base.mul_transform(charger::holster(model, 1.));
                for i in 0..180 {
                    let t = i as f32 / 60.;
                    let d = (t - StolenCable::PICKUP).max(0.) * 4.4;
                    let pos = goal.center + (exit - goal.center).with_y(0.).normalize() * d;
                    motion.rush = 1.;
                    let root = goal.depart(&mut motion, role, pos, exit, t, t);
                    let take = goal.take(root, &motion, t);
                    let plug = root.mul_transform(take.plug);
                    assert!(plug.translation.distance(last.translation) < 0.18);
                    if t <= 0.795 {
                        assert!(plug.translation.distance(last.translation) < 0.0001);
                    }
                    last = plug;
                    goal.pullback = ease(t, 0., 0.22);
                    let (mut pose, _, held) =
                        solve(&skin, role, &motion, root, Some(goal), Some(take));
                    hands::articulate(&mut pose.joints, &skin.bind, root, None, Some(held));
                    assert!(pose.joints.iter().all(Transform::is_finite));
                    let [rear, _] = grips(root.mul_transform(pose.prop));
                    finger_contact(root, &pose, RIGHT, rear, REAR_R);
                    if t >= 0.8 {
                        finger_contact(
                            root,
                            &pose,
                            LEFT,
                            plug.mul_transform(charger::grip(model)),
                            charger::handle_radius(model),
                        );
                    }
                }
                assert!(last.translation.distance(base.translation) > 6.);
            }
        }
    }
}
