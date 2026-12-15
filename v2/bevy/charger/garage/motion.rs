//! Kinematic frames for the service hardware. Positive head X is A, as
//! on the working cable rig. The rack and the cart share the same stops.
use super::*;

pub(super) const CART: f32 = 0.97;
pub(super) const UPPER: f32 = 0.682;
pub(super) const LOWER: f32 = 0.213;
const CRADLE_PITCH: f32 = -0.16;

pub(super) fn ramp(t: f32, a: f32, b: f32) -> f32 {
    let t = ((t - a) / (b - a)).clamp(0., 1.);
    t * t * (3. - 2. * t)
}

pub(super) fn side(head: usize) -> f32 {
    if head == 0 { 1. } else { -1. }
}

#[derive(Clone, Copy)]
pub(super) struct Layout {
    pub model: usize,
    pub ac: bool,
    /// Usable width of the service door.
    pub width: f32,
    pub bottom: f32,
    pub top: f32,
    pub front: f32,
    pub k: f32,
}

impl Layout {
    pub fn new(model: usize) -> Self {
        let size = size(model);
        let ac = model == 1;
        Self {
            model,
            ac,
            width: size.width - if ac { 0.094 } else { 0.17 },
            bottom: if ac { 0.827 } else { 0.185 },
            top: size.height - if ac { 0.088 } else { 0.168 },
            front: 0.5 * size.depth,
            k: match model {
                1 => 0.695,
                2 => 1.,
                _ => 1.12,
            },
        }
    }

    pub fn hinge(&self) -> Vec3 {
        vec3(-self.width * 0.5 - 0.011, 0., self.front + 0.017)
    }
    pub fn latch(&self) -> Vec3 {
        let x = self.width * 0.5 - if self.ac { 0.022 } else { 0.036 };
        vec3(x, if self.ac { 1.089 } else { 0.879 }, self.front + 0.030)
    }

    pub fn door(&self, opening: f32) -> Transform {
        let pivot = self.hinge();
        let travel = ((opening - 0.15) / 0.85).clamp(0., 1.);
        let turn = Quat::from_rotation_y(-2.36 * travel);
        Transform::from_translation(pivot - turn * pivot).with_rotation(turn)
    }

    pub fn seat(&self, head: usize) -> Vec3 {
        vec3(
            side(head) * self.width * if self.ac { 0.214 } else { 0.245 },
            self.bottom + self.k * 0.24 + 0.014,
            self.front - self.k * 0.151,
        )
    }

    pub fn cover(&self) -> Vec3 {
        let module = self.seat(0);
        vec3(0., module.y + 0.198 * self.k, module.z + 0.094 * self.k)
    }

    pub fn cover_width(&self) -> f32 {
        self.width - 0.052
    }

    pub fn cover_lug(&self, side: f32) -> Vec3 {
        vec3(side * 0.252 * self.cover_width(), -0.075 * self.k, 0.)
    }

    pub fn cover_rest(&self) -> Transform {
        Transform::from_xyz(CART, 1.105, 0.358).with_rotation(Quat::from_rotation_x(-0.13))
    }

    pub fn cart_stop(&self, head: usize, spare: bool) -> Transform {
        let shelf = if spare { UPPER } else { LOWER };
        let slot = if dual(self.model) {
            0.142 * side(head)
        } else {
            0.
        };
        // At this tilt the clipped elbow and exposed end extend 116 mm
        // ahead of the face on the nominal unit. Keep that end inside
        // the front rail even on the taller, deeper fleet cartridge.
        let depth = 0.835 - 0.116 * self.k;
        Transform::from_xyz(CART + slot, shelf + 0.189 * self.k, depth)
            .with_rotation(Quat::from_rotation_x(CRADLE_PITCH))
            .with_scale(Vec3::splat(self.k))
    }

    pub fn retainer(&self, head: usize) -> Vec3 {
        self.seat(head) + vec3(side(head) * 0.067, 0.114, 0.072) * self.k
    }

    pub fn guide(&self, head: usize) -> Vec3 {
        self.seat(head) + vec3(side(head) * 0.059, -0.140, 0.077) * self.k
    }

    pub fn controller(&self) -> Vec3 {
        vec3(
            0.,
            self.top - self.k * 0.162,
            self.front - self.k * 0.13 - if self.ac { 0.022 } else { 0. },
        )
    }

    pub fn fan(&self, head: usize) -> Vec3 {
        self.controller() + vec3(0.098 * side(head), -0.246, -0.008) * self.k
    }

    pub fn rack(&self) -> Vec3 {
        let high = self.fan(0).y - 0.159 * self.k;
        let low = self.cover().y + 0.105 * self.k;
        vec3(0., (low + high) * 0.5, self.front - 0.121 * self.k)
    }

    pub fn modules(&self) -> usize {
        match self.model {
            1 => 0,
            2 => 2,
            _ => 3,
        }
    }

    pub fn module_pitch(&self) -> f32 {
        let span = self.fan(0).y - self.cover().y - 0.264 * self.k;
        span / self.modules().max(1) as f32
    }

    pub fn module_slot(&self, i: usize) -> Vec3 {
        self.rack() + Vec3::Y * self.module_pitch() * (i as f32 + 0.5 - self.modules() as f32 * 0.5)
    }

    pub fn module_grip(&self) -> Vec3 {
        vec3(self.cover_width() * 0.394, 0., 0.038 * self.k)
    }

    pub fn module_lid(&self) -> f32 {
        self.module_pitch() * 0.5 - 0.016 * self.k
    }

    pub fn module_control(&self) -> Vec3 {
        vec3(
            self.cover_width() * 0.230,
            self.module_lid() + 0.0055 * self.k,
            -0.066 * self.k,
        )
    }

    /// The lid of the removable core sits just proud of the drawer top.
    /// Its rear edge clears the cabinet only at full extension.
    pub fn module_core(&self) -> Vec3 {
        vec3(
            -0.116 * self.cover_width(),
            self.module_lid(),
            -0.093 * self.k,
        )
    }

    pub fn core_pull(&self) -> Vec3 {
        vec3(0., 0.008, 0.033) * self.k
    }

    fn swap(&self, pose: &Pose, i: usize) -> Transform {
        let start = self.frame(pose, Joint::Module(i)).translation + self.module_core();
        let t = pose.module_swap[i].clamp(0., 1.);
        let travel = (1. - (2. * t - 1.).abs()) * ramp(pose.module_travel[i], 0.97, 1.);
        // Reserve 11% at both ends for the worker's grip. Clear the
        // pocket before turning towards the near handoff at mid-swap.
        let lift = ramp(travel, 0.22, 0.42);
        let clear = ramp(travel, 0.39, 0.80);
        let drop = ramp(travel, 0.52, 0.90);
        let delta = vec3(-0.166 * clear, 0.114 * lift - 0.528 * drop, 0.47 * clear);
        let turn = Quat::from_euler(EulerRot::YXZ, -0.20 * clear, 0.36 * clear, 0.043 * drop);
        Transform::from_translation(start + delta * self.k).with_rotation(turn)
    }

    /// Move straight out along the rails until the back clears the door.
    /// The lift then comes around the front edge of the cart. Removed units
    /// go on the lower shelf so a replacement stays accessible above.
    fn cartridge(&self, head: usize, spare: bool, travel: f32) -> Transform {
        let start = self.seat(head);
        let withdrawn = start + Vec3::Z * 0.39 * self.k;
        let lift = ((travel - 0.41) / 0.59).clamp(0., 1.);
        let at = if travel <= 0.41 {
            start.lerp(withdrawn, ramp(travel, 0., 0.41))
        } else {
            let stop = self.cart_stop(head, spare).translation;
            // Cross the upright at full extension, then set down on the
            // tilted pads only after the rear plug is inside the shelf.
            let ease = |a, b| ramp(lift, a, b);
            let clearance = 1.208;
            vec3(
                withdrawn.x + (stop.x - withdrawn.x) * ease(0.11, 0.78),
                withdrawn.y
                    + (stop.y - withdrawn.y) * ease(0., 0.75)
                    + (4. * lift * (1. - lift)).powi(2) * 0.102,
                withdrawn.z + (clearance - withdrawn.z) * ease(0., 0.38)
                    - (clearance - stop.z) * ease(0.71, 0.93),
            )
        };
        Transform::from_translation(at)
            .with_rotation(Quat::from_rotation_x(CRADLE_PITCH * ramp(lift, 0., 0.64)))
            .with_scale(Vec3::splat(self.k))
    }

    /// When offered up crooked, the tail rests between the guide lips
    /// while the handle sweeps a wider arc at the front. The first few
    /// inches of engagement in the runners take out the lateral play.
    fn insert(&self, pose: &Pose, i: usize) -> Transform {
        let fitted = pose.fitted[i].clamp(0., 1.);
        let mut part = self.cartridge(i, true, 1. - fitted);
        let held = ramp(fitted, 0.50, 0.61);
        let offset = pose.alignment[i].clamp(-1., 1.) * held;
        let proud = pose.short_seat[i].clamp(0., 1.);
        let mut out = (part.translation.z - self.seat(i).z) / self.k;
        // Keep the trailing end of a rejected unit in its runner. Uneven
        // pressure can leave one shoulder ahead of the other.
        let stop = (0.206 + 0.070 * offset.abs().min(0.55)) * proud;
        let press = (1. - out / 0.39).clamp(0., 1.) * held;
        part.translation.z += stop * press * self.k;
        out += stop * press;
        let skew = offset * ramp(out, 0.146, 0.207);
        let yaw = 0.148 * skew;
        let lever = (out * 0.5 + 0.1).min(0.24);
        part.translation.x += lever * yaw.tan() * self.k;
        part.rotation = Quat::from_euler(EulerRot::YXZ, yaw, 0., -0.041 * skew) * part.rotation;
        part
    }

    fn lever(&self, pose: &Pose, i: usize) -> Transform {
        let loose = pose.retainers[i].clamp(0., 1.);
        let wind = pose.torque[i].clamp(0., 1.) * (1. - loose);
        let angle = side(i) * (0.038 * wind - 1.55 * loose);
        // Spring travel is independent of normal lever rotation. The
        // over-centre cam draws the pivot back without lifting the latch.
        Transform::from_translation(self.retainer(i) - Vec3::Z * (self.k * 0.0045 * wind))
            .with_rotation(Quat::from_rotation_z(angle))
            .with_scale(Vec3::splat(self.k))
    }

    pub fn frame(&self, pose: &Pose, joint: Joint) -> Transform {
        let scaled = |p| Transform::from_translation(p).with_scale(Vec3::splat(self.k));
        match joint {
            Joint::Frame => Transform::IDENTITY,
            Joint::Door => self.door(pose.door),
            Joint::Latch => self
                .door(pose.door)
                .mul_transform(scaled(self.latch()).with_rotation(Quat::from_rotation_z(
                    -FRAC_PI_2 * (pose.door / 0.15).clamp(0., 1.),
                ))),
            Joint::Shield => {
                let t = pose.shield.clamp(0., 1.);
                let start = self.cover();
                let stop = self.cover_rest();
                // Pull straight off the guard, arc over the spares,
                // push to the backboard and lower onto both pegs.
                let v = ramp(t, 0.16, 0.75);
                let lift = ramp(t, 0.16, 0.56) - ramp(t, 0.56, 1.);
                let z = ramp(t, 0., 0.16) - ramp(t, 0.74, 0.88);
                let p = start.lerp(stop.translation, v) + vec3(0., 0.233 * lift, 0.283 * z);
                Transform::from_translation(p).with_rotation(Quat::IDENTITY.slerp(stop.rotation, v))
            }
            Joint::Retainer(i) => self.lever(pose, i),
            Joint::Cam(i) => {
                let turn = gauge_angle(pose.torque[i]);
                self.lever(pose, i)
                    .mul_transform(Transform::from_rotation(Quat::from_rotation_z(turn)))
            }
            // The captive crossbar slides below the whole service tail.
            // Even a loose guide can be closed behind the access door.
            Joint::Guide(i) => scaled(self.guide(i) - Vec3::Y * 0.061 * self.k * pose.guide[i]),
            Joint::Original(i) => self.cartridge(i, false, pose.removed[i]),
            Joint::Spare(i) => self.insert(pose, i),
            Joint::Module(i) | Joint::Slide(i) => {
                let reach = if joint == Joint::Slide(i) {
                    0.140
                } else {
                    0.280
                };
                let dz = reach * self.k * pose.module_travel[i].clamp(0., 1.);
                Transform::from_translation(self.module_slot(i) + Vec3::Z * dz)
            }
            Joint::Core(i) => self.swap(pose, i),
            Joint::Control(i) => {
                let base = self.frame(pose, Joint::Module(i)).translation;
                let angle = match power::Condition::at(pose, i) {
                    power::Condition::Standby => 0.14,
                    power::Condition::Tripped => 0.,
                    _ => -0.14,
                };
                scaled(base + self.module_control()).with_rotation(Quat::from_rotation_z(angle))
            }
            Joint::Fan(i) => scaled(self.fan(i)),
        }
    }
}

/// A changing target speed must never jump the blades to a new phase.
/// Integrate the exponential spin-up and coast exactly for each frame
/// of service time. The stationary cage has no motor attached.
#[derive(Default)]
pub(super) struct FanDrive {
    last: Option<f32>,
    omega: f32,
    angle: f32,
}

impl FanDrive {
    fn demand(l: Layout, pose: &Pose, side: usize) -> f32 {
        if !pose.powered || l.ac {
            return 0.;
        }
        let mut demand = 0.;
        let mut hot = false;
        for i in 0..l.modules() {
            let condition = power::Condition::live(pose, i);
            hot |= condition == power::Condition::Hot;
            demand += condition.load(pose.module_load[i]);
        }
        let duty = if hot { 1. } else { demand / l.modules() as f32 };
        (4.6 + 13.7 * duty) * (1. + 0.054 * side as f32)
    }

    pub fn advance(&mut self, l: Layout, pose: &Pose, side: usize) -> Quat {
        let desired = Self::demand(l, pose, side);
        let Some(last) = self.last.replace(pose.seconds) else {
            self.omega = desired;
            return Quat::IDENTITY;
        };
        let dt = (pose.seconds - last).max(0.);
        let response = if desired > self.omega { 5.8 } else { 2.6 };
        let change = (self.omega - desired) * (1. - (-response * dt).exp());
        self.angle = (self.angle + desired * dt + change / response).rem_euclid(TAU);
        self.omega -= change;
        if self.omega < 0.02 {
            self.omega = 0.;
        }
        Quat::from_rotation_z(self.angle)
    }
}

pub(super) fn gauge_angle(torque: f32) -> f32 {
    (0.5 - torque.clamp(0., 1.)) * 3.8
}

#[derive(Clone, Copy, PartialEq)]
pub(super) enum Joint {
    Frame,
    Door,
    Latch,
    Shield,
    Retainer(usize),
    Cam(usize),
    Guide(usize),
    Original(usize),
    Spare(usize),
    Module(usize),
    Slide(usize),
    Control(usize),
    Core(usize),
    Fan(usize),
}

/// The hand and the click target follow precisely the same rigid part.
/// When the slot is empty, Cassette points to the centre of its rails.
pub(crate) fn target(model: usize, pose: &Pose, part: Part) -> Vec3 {
    let l = Layout::new(model);
    let anchor = |joint, p| l.frame(pose, joint).transform_point(p);
    let grip = vec3(0., 0.021, 0.067);
    match part {
        Part::Door => {
            // Follow the outside lever on entry and the back of the
            // tongue when the open door is facing the worker.
            let transfer = ((pose.door - 0.43) / 0.32).clamp(0., 1.);
            anchor(
                Joint::Latch,
                vec3(0., -0.046, 0.023).lerp(vec3(0.019, 0., -0.065), transfer),
            )
        }
        Part::Reader => anchor(Joint::Door, instruments::reader(model)),
        Part::Display => {
            let c = instruments::Console::for_model(model);
            let (x, y, ..) = c.layout();
            anchor(Joint::Door, c.at(x, y, 0.044))
        }
        Part::Shield => anchor(Joint::Shield, Vec3::Z * 0.012),
        Part::Retainer(i) => anchor(Joint::Retainer(i), vec3(-0.05 * side(i), 0., 0.014)),
        Part::Guide(i) => anchor(Joint::Guide(i), vec3(-0.059 * side(i), 0., 0.017)),
        Part::Old(i) => anchor(Joint::Original(i), grip),
        Part::Spare(i) => anchor(Joint::Spare(i), grip),
        Part::Cassette(i) => {
            if pose.fitted[i] > 0. {
                anchor(Joint::Spare(i), grip)
            } else if pose.removed[i] < 1. {
                anchor(Joint::Original(i), grip)
            } else {
                l.seat(i)
            }
        }
        Part::Controller => l.controller() + Vec3::Z * 0.03,
        Part::Fan => l.fan(0) + Vec3::Z * 0.045,
        Part::Rack => l.rack() + Vec3::Z * 0.021,
        Part::Module(i) => anchor(Joint::Module(i), l.module_grip()),
        Part::ModuleCore(i) => anchor(Joint::Core(i), l.core_pull()),
        Part::ModuleControl(i) => anchor(Joint::Control(i), vec3(0., 0.002, 0.)),
    }
}
