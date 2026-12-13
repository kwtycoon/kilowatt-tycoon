//! Pin-to-pin kinematics. Parts are authored together in the travelling
//! pose. A ram's mount and eye belong to different links of the same rig.
use super::*;

#[derive(Clone, Copy, Component, Debug, PartialEq)]
pub(in crate::live) struct Action {
    kind: VehicleType,
    pub travel: f32,
    pub steer: f32,
    pub slew: f32,
    pub lift: f32,
    pub reach: f32,
    pub curl: f32,
    pub loaded: f32,
}

#[derive(Clone, Copy, Component, Debug, PartialEq)]
pub(in crate::live) struct Run {
    pub side: f32,
    pub pitch: f32,
    pub top: bool,
}

impl Run {
    pub(in crate::live) fn roll(&self, distance: f32, turn: f32) -> Transform {
        let d = (distance - self.side * turn).rem_euclid(self.pitch);
        Transform::from_xyz(0., 0., if self.top { d } else { -d })
    }
}

fn about(p: Vec3, q: Quat) -> Transform {
    Transform::from_translation(p - q * p).with_rotation(q)
}

impl Action {
    pub(in crate::live) fn new(kind: VehicleType) -> Self {
        Self {
            kind,
            travel: 0.,
            steer: 0.,
            slew: 0.,
            lift: 0.,
            reach: 0.,
            curl: 0.,
            loaded: if kind == Excavator { 0. } else { 1. },
        }
    }

    pub(in crate::live) fn house(&self) -> Transform {
        about(crawler::TURRET, Quat::from_rotation_y(self.slew))
    }

    fn pin(&self, pin: Pin) -> Transform {
        let (pivot, elbow, wrist) = match self.kind {
            HaulTruck => (truck::HINGE, Vec3::ZERO, Vec3::ZERO),
            WheelLoader => (loader::ROOT, loader::ROOT, loader::WRIST),
            Bulldozer => (crawler::PUSH, Vec3::ZERO, Vec3::ZERO),
            Excavator => (crawler::BASE, crawler::ELBOW, crawler::WRIST),
            _ => unreachable!(),
        };
        if pin == Pin::Frame {
            return Transform::IDENTITY;
        }
        let mut t = self.house();
        if pin == Pin::House {
            return t;
        }
        for (bone, p, angle) in [
            (Pin::Lift, pivot, self.lift),
            (Pin::Stick, elbow, self.reach),
            (Pin::Bucket, wrist, self.curl),
        ] {
            t = t.mul_transform(about(p, Quat::from_rotation_x(angle)));
            if pin == bone {
                break;
            }
        }
        t
    }

    pub(in crate::live) fn tool_tip(&self) -> Vec3 {
        let (joint, tip) = match self.kind {
            HaulTruck => (Pin::Lift, truck::TIP),
            WheelLoader => (Pin::Bucket, loader::TIP),
            Bulldozer => (Pin::Lift, crawler::BLADE),
            Excavator => (Pin::Bucket, crawler::TIP),
            _ => unreachable!(),
        };
        self.pin(joint).transform_point(tip)
    }

    pub(super) fn at(&self, part: Part) -> Transform {
        match part {
            Part::Rigid(pin) => self.pin(pin),
            Part::Load => {
                let (joint, bottom) = if self.kind == HaulTruck {
                    (Pin::Lift, 2.6)
                } else if self.kind == Excavator {
                    (Pin::Bucket, 0.221)
                } else {
                    (Pin::Bucket, 0.32)
                };
                // Let the rock line subside into the body as it empties.
                let fraction = self.loaded.clamp(0.001, 1.);
                self.pin(joint).mul_transform(
                    Transform::from_xyz(0., bottom * (1. - fraction), 0.)
                        .with_scale(vec3(1., fraction, 1.)),
                )
            }
            Part::Ram { toe, clevis, rod } => {
                let start = self.pin(toe.0).transform_point(toe.1);
                let end = self.pin(clevis.0).transform_point(clevis.1);
                let (from, to) = if rod { (end, start) } else { (start, end) };
                let rest = toe.1.distance(clevis.1);
                let length = if rod {
                    0.92 * from.distance(to)
                } else {
                    (0.63 * rest).min(0.95 * from.distance(to))
                };
                Transform::from_translation(from)
                    .with_rotation(Quat::from_rotation_arc(
                        Vec3::Y,
                        (to - from).normalize_or_zero(),
                    ))
                    .with_scale(vec3(1., length, 1.))
            }
            Part::Roller { at, steer } => Transform::from_translation(at).with_rotation(
                Quat::from_rotation_y(if steer { self.steer } else { 0. })
                    * Quat::from_rotation_x(self.travel / at.y),
            ),
            Part::Track(run) => run.roll(self.travel, 0.),
        }
    }
}

pub(super) fn perform(
    active: Query<(&Action, &Children), Changed<Action>>,
    mut links: Query<(&Part, &mut Transform, &mut Visibility)>,
) {
    for (pose, children) in &active {
        for e in children.iter() {
            if let Ok((part, mut transform, mut visibility)) = links.get_mut(e) {
                transform.set_if_neq(pose.at(*part));
                if matches!(part, Part::Load) {
                    visibility.set_if_neq(if pose.loaded < 0.01 {
                        Visibility::Hidden
                    } else {
                        Visibility::Inherited
                    });
                }
            }
        }
    }
}
