//! World-space marks. A take can start on any frame. No shot depends on
//! a random visit, a game-time speed or an accumulated velocity.
use super::*;
use crate::live::traffic::quarry::Action;
use std::f32::consts::FRAC_PI_2;

pub(super) const WC: Vec3 = vec3(-2.291, 0., -10.34);
pub(super) const TRAILER: Vec3 = vec3(16.73, 0., -14.014);
pub(super) const TURNTABLE: Vec3 = vec3(10.214, 0., -10.367);
pub(super) const LAST: Vec3 = vec3(26., 0., -0.424);
pub(in crate::live) const WALK: f32 = 11.;
pub(in crate::live) const CHARGE: f32 = 806. / 30.;
// Loose rock reaches the office before the cutting edge.
pub(super) const HIT: f32 = 694. / 30.;
pub(super) const BANK: f32 = HIT - 0.392;
pub(super) const STOP: f32 = HIT + 2.437;
const LANE: f32 = -9.017;
const EDGE: f32 = 0.082;
pub(super) const HALF: f32 = 3.238;
pub(super) const HITCH: Vec3 = vec3(-HALF, 0., -1.512);

pub(in crate::live) fn ramp(t: f32, from: f32, to: f32) -> f32 {
    let k = ((t - from) / (to - from)).clamp(0., 1.);
    k * k * (3. - 2. * k)
}

pub(super) fn track(t: f32) -> f32 {
    let u = (t - 11.218).clamp(0., 6.36);
    // Ramp up and back down to a constant stride. The lens uses the
    // very same profile with a little lead in front of the presenter.
    let knee = 0.71;
    let production = |v: f32| v.min(knee).powi(2) / (2. * knee) + (v - knee).max(0.);
    1.353 * (production(u) - ((u - 6.36 + knee).max(0.)).powi(2) / (2. * knee))
}

pub(super) fn host(t: f32) -> (Transform, bool) {
    if t < WALK {
        return (
            Transform::from_xyz(-8.654, 0., 0.423).with_rotation(Quat::from_rotation_y(0.196)),
            false,
        );
    }
    let walk = ramp(t, 11., 11.691) - ramp(t, 16.915, 17.742);
    let yaw = 0.104 + 1.178 * walk;
    (
        Transform::from_xyz(7.268 + track(t), 0., 0.86).with_rotation(Quat::from_rotation_y(yaw)),
        (11.27..17.53).contains(&t),
    )
}

// Integral of a smooth speed change. Stops, gear changes and the
// pedestrian's shorter steps all keep a continuous velocity.
pub(super) fn runout(t: f32, start: f32, duration: f32) -> f32 {
    let u = ((t - start) / duration).clamp(0., 1.);
    duration * u.powi(3) * (1. - 0.5 * u) + (t - start - duration).max(0.)
}

const REAR: f32 = 5.66;
const HALT: f32 = -10.031;
// First tyre contact. The gear change leaves the cab still while Ant
// switches to a quieter voice. Prop release and Pat's steps share this mark.
pub(super) const CONTACT: f32 = 8.25;
const REVERSE: f32 = CONTACT - 1.841;

fn haul(t: f32, rig: &mut Action) -> Transform {
    // Specify the track of the *rear axle*. An S-curve into the bay
    // finishes while the wheels are turning forwards. After the stop
    // the entire reversing manoeuvre stays on one straight line.
    // At the first aerial mark the tail has cleared the excavator.
    // Roll up to the passing speed on the straight. Join the original
    // braking curve at the same axle position and velocity.
    let braking = |s| (17.446 - HALT) * (1. - ramp(s, -1.613, 4.562));
    let join = 2.60;
    let forward = if t < join {
        let span = 4.562 + 1.613;
        let q = (join + 1.613) / span;
        let speed = (17.446 - HALT) * 6. * q * (1. - q) / span;
        let s = (t / join).clamp(0., 1.);
        (5.035 - HALT).lerp(braking(join), ramp(s, 0., 1.))
            + join * s * (1. - s) * (speed * s - 0.542 * (1. - s))
    } else {
        braking(t)
    };
    let back = 4.674 * runout(t, REVERSE, 1.121);
    let lane = -13.714;
    let change = WC.z - 1.534 - lane;
    let span = -0.349 - HALT;
    let u = (1. - forward / span).clamp(0., 1.);
    let slope = |s: f32| -30. * change * s * s * (1. - s).powi(2) / span;
    let velocity = slope(u);
    let bend = 60. * change * u * (1. - u) * (1. - 2. * u) / span.powi(2);
    let yaw = Quat::from_rotation_y(FRAC_PI_2 - velocity.atan());
    let rear = vec3(
        HALT + forward + back,
        0.,
        lane + change * u.powi(3) * (10. - 15. * u + 6. * u * u),
    );
    let pivot = rear - yaw * Vec3::Z * REAR;
    rig.steer = ((REAR - 0.12) * bend / (1. + velocity * velocity).powf(1.5)).atan();
    // Integrate the extra distance in the bend for tread rotation.
    let ds = u / 16.;
    let curve: f32 = (0..16)
        .map(|j| (1. + slope(ds * (j as f32 + 0.5)).powi(2)).sqrt() - 1.)
        .sum();
    rig.travel = rear.x - 17.446 - curve * span * ds;
    Transform::from_translation(pivot).with_rotation(yaw)
}

// Work backwards from the actual position of the displaced wall. The
// edge, not the vehicle origin, is at the wall on the contact frame.
// Speed is continuous on impact, then falls with resistance to the push.
fn dozer(t: f32, action: &mut Action) -> Transform {
    let wall = TRAILER + drag(HIT);
    let yaw = angle(HIT);
    let face = wall.x + (HALF + (LANE - wall.z) * yaw.sin()) / yaw.cos();
    action.lift = -0.032;
    let touch = face + EDGE - action.tool_tip().z;
    let speed = 3.96;
    let stroke = 3.891;
    let run = |s: f32| speed * runout(s, 18.113, 2.231);
    let home = touch + run(HIT);
    let u = ((t - HIT) / (STOP - HIT)).clamp(0., 1.);
    let load = stroke * (1. - (1. - u).powf(speed * (STOP - HIT) / stroke));
    let back = 13.194 * ramp(t, STOP + 0.152, 29.987);
    let x = home - run(t.min(HIT)) - load + back;
    action.lift += 0.221 * ramp(load, 0.212, 3.298);
    action.travel = x - home;
    Transform::from_xyz(x, 0., LANE).with_rotation(Quat::from_rotation_y(FRAC_PI_2))
}

#[derive(Component, Clone, Copy, PartialEq)]
pub(in crate::live) enum Rig {
    Pass,
    Scoop,
    Loader,
    Push,
    Plug,
}

impl Rig {
    pub(super) fn kind(self) -> VehicleType {
        match self {
            Self::Pass | Self::Plug => HaulTruck,
            Self::Scoop => Excavator,
            Self::Loader => WheelLoader,
            Self::Push => Bulldozer,
        }
    }

    pub(super) fn pose(self, t: f32) -> (Transform, Action) {
        let mut rig = Action::new(self.kind());
        let mut at = Transform::IDENTITY;
        match self {
            Self::Pass => {
                at = haul(t, &mut rig);
            }
            Self::Scoop => {
                let reach = ramp(t, 12.391, 16.741);
                let pull = ramp(t, 13.426, 16.698);
                let clear = ramp(t, 16.673, 18.42);
                rig.slew = -0.042 - 1.383 * reach + 1.796 * ramp(t, 17.38, 21.478);
                rig.lift = 0.546 - 0.217 * reach + 0.486 * clear;
                rig.reach = 0.046 + 0.217 * pull;
                rig.curl = -0.334 - 0.101 * pull + 0.232 * clear;
                at.translation = TURNTABLE - Vec3::Z * 3.915;
            }
            Self::Push => at = dozer(t, &mut rig),
            Self::Loader => {
                at.translation = vec3(-22., 0., -2.41);
                rig.lift = 0.103;
            }
            Self::Plug => {
                at.translation = LAST;
            }
        }
        (at, rig)
    }

    pub(super) fn tip(self, t: f32) -> Vec3 {
        let (at, rig) = self.pose(t);
        at.transform_point(rig.tool_tip())
    }

    pub(super) fn visible(self, t: f32) -> bool {
        match self {
            Self::Pass => t < WALK,
            Self::Scoop | Self::Push | Self::Loader | Self::Plug => true,
        }
    }
}

pub(super) fn crush(t: f32) -> f32 {
    let (truck, _) = Rig::Pass.pose(t.max(REVERSE));
    let wheel = truck.transform_point(vec3(-1.534, 0., REAR));
    // Rear tyre reaches the crushed shell only after the tailgate has
    // tilted it. The plastic stays down when the wheel has travelled on.
    ramp(wheel.x, WC.x - 1.771, WC.x + 0.027)
}

pub(super) fn drag(t: f32) -> Vec3 {
    let touch = 14.023;
    let corner = Rig::Scoop.tip(t.clamp(touch, 16.744));
    // Rotate around the tooth that's pulling, not the building centre.
    let turn = Quat::from_rotation_y(angle(t));
    (corner - Rig::Scoop.tip(touch)).with_y(0.) + HITCH - turn * HITCH
}

pub(super) fn angle(t: f32) -> f32 {
    -0.068 * ramp(t, 14.06, 16.77) + 0.012 * ramp(t, 16.78, 17.14)
}

// Convert the real cutting edge into office coordinates, including the
// skid angle left by the excavator. Plastic deformation survives reverse.
pub(super) fn gap(t: f32) -> f32 {
    let blade = Rig::Push.tip(t.min(STOP)) - Vec3::X * EDGE;
    let point = Quat::from_rotation_y(-angle(t)) * (blade - TRAILER - drag(t));
    point.x - HALF
}

pub(super) fn crush_depth(t: f32) -> f32 {
    if t < HIT {
        return 0.;
    }
    (-gap(t)).max(0.)
}

pub(super) fn fold(t: f32) -> f32 {
    ramp(crush_depth(t), 0., 3.499)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn rear_wheel_passes_clear_then_reverses_onto_shell() {
        for frame in 0..=191 {
            let t = frame as f32 / 30.;
            assert_eq!(crush(t), 0.);
            let front = Rig::Pass.pose(t).0;
            for axle in [0.12, 5.66] {
                let near = front.transform_point(vec3(-1.534, 1.102, axle));
                assert!((near.x - WC.x).abs() > 1.68 || WC.z - near.z > 0.956);
            }
        }
        assert!(crush(CONTACT + 0.18) > 0. && crush(CONTACT + 0.18) < 1.);
        assert_eq!(crush(CONTACT + 0.76), 1.);
        assert_eq!(crush(10.), 1.);
    }

    #[test]
    fn rear_axle_rolls_without_side_slip_or_creeping_in_neutral() {
        let mut previous = Rig::Pass.pose(0.);
        let axle = |body: Transform| body.transform_point(Vec3::Z * REAR);
        for frame in 1..=1320 {
            let t = frame as f32 / 120.;
            let now = Rig::Pass.pose(t);
            let velocity = axle(now.0) - axle(previous.0);
            let side = now.0.rotation.slerp(previous.0.rotation, 0.5) * Vec3::X;
            assert!(side.dot(velocity).abs() < 0.00002, "sliding at {t}");
            assert!(
                ((now.1.travel - previous.1.travel).abs() - velocity.length()).abs() < 0.00005,
                "wheel slip at {t}"
            );
            if (4.58..REVERSE).contains(&t) {
                assert_eq!(velocity, Vec3::ZERO);
            }
            if t >= REVERSE {
                assert!((axle(now.0).z - (WC.z - 1.534)).abs() < 0.0001);
                assert!(now.1.steer.abs() < 0.001);
            }
            previous = now;
        }
    }

    #[test]
    fn tracking_shot_and_office_follow_the_hardware() {
        let rear = HITCH;
        let hitch = TRAILER + rear;
        for frame in 0..=84 {
            let t = (14.023 + frame as f32 / 30.).min(16.744);
            let tip = Rig::Scoop.tip(t);
            assert!(
                tip.xz().distance(
                    (hitch + drag(t) + Quat::from_rotation_y(angle(t)) * rear - rear).xz()
                ) < 0.054,
                "{tip:?}"
            );
            assert!((0.677..3.28).contains(&tip.y));
        }
        assert!(drag(17.).length() > 5.);
        let near = TRAILER + drag(BANK) + Quat::from_rotation_y(angle(BANK)) * vec3(HALF, 0., 0.);
        let pushing = Rig::Push.tip(BANK);
        assert!((pushing.z - near.z).abs() < 0.34);
        assert!((1.237..1.763).contains(&(pushing.x - near.x)));
        assert_eq!(fold(BANK), 0.);
        assert_eq!(fold(HIT - 0.001), 0.);
        assert!(crush_depth(HIT) < 0.0001);
        assert!(crush_depth(HIT + 0.15) > 0.16);
        let mut depth = 0.;
        for f in 660..900 {
            let next = crush_depth(f as f32 / 30.);
            assert!(next >= depth - 0.001);
            depth = next;
        }
        assert!(depth > 3.6 && depth < 4.32);
        assert!(fold(STOP - 0.65) > 0.98);
        assert!(track(21.) > 7.);
        assert_eq!(Rig::Plug.pose(29.).0.rotation, Quat::IDENTITY);
    }
}
