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

    pub fn rear_hinge(&self) -> Vec3 {
        vec3(-0.5 * self.width - 0.013, 0., -self.front - 0.018)
    }

    pub fn rear(&self, opening: f32) -> Transform {
        let pivot = self.rear_hinge();
        let turn = Quat::from_rotation_y(2.26 * ramp(opening, 0.10, 1.));
        Transform::from_translation(pivot - turn * pivot).with_rotation(turn)
    }
    /// +X to the worker's right as seen from behind the cabinet.
    pub fn distribution(&self) -> Transform {
        let depth = if self.model == 2 {
            0.059
        } else {
            0.098 * self.k
        };
        Transform::from_xyz(0., self.bottom, -self.front + depth)
            .with_rotation(Quat::from_rotation_y(std::f32::consts::PI))
            .with_scale(Vec3::splat(self.k))
    }
    pub fn span(&self) -> f32 {
        (self.width - 0.042) / self.k
    }

    pub fn branch(&self, i: usize) -> Vec3 {
        vec3(
            0.127 * (i as f32 - 0.5 * (self.modules() as f32 - 1.)),
            0.758,
            0.027,
        )
    }

    pub fn guard(&self) -> Vec3 {
        vec3(0., 0.847, 0.049)
    }

    pub fn filter(&self) -> Vec3 {
        self.fan(0).with_x(0.) + vec3(0., -0.128, 0.037) * self.k
    }

    fn carrier(&self, pose: &Pose) -> Transform {
        let t = pose.filter_travel.clamp(0., 1.);
        // The rear lip must first slide fully past the gasket. The stops
        // then turn the carrier down towards the worker, like a writing desk.
        let angle = 0.63 * ramp(t, 0.78, 1.);
        let turn = Quat::from_rotation_x(angle);
        let pivot = Vec3::Z * (0.183 * self.k);
        let p = self.filter() + Vec3::Z * (0.352 * self.k * ramp(t, 0., 0.91));
        Transform::from_translation(p + turn * pivot - pivot).with_rotation(turn)
    }

    pub fn section(&self, i: usize) -> Vec3 {
        vec3(
            (i as f32 - 1.) * (self.width - 0.045 - 0.043 * self.k) / 3.,
            0.012 * self.k,
            -0.101 * self.k,
        )
    }
    fn element(&self, pose: &Pose) -> Transform {
        let tray = self.carrier(pose);
        if let Some((i, t, _)) = pose.knock {
            // A short local deflection followed by two damped rebounds.
            let hit = ramp(t, 0.13, 0.26) - ramp(t, 0.26, 0.39);
            let return_stroke = ramp(t, 0.26, 0.39) - ramp(t, 0.39, 0.51);
            let bounce = ramp(t, 0.39, 0.51) - ramp(t, 0.51, 0.65);
            let travel = hit - 0.52 * return_stroke + 0.20 * bounce;
            let roll = -(i as f32 - 1.) * 0.039 * travel;
            return tray.mul_transform(
                Transform::from_xyz(0., -0.006 * self.k * travel, 0.)
                    .with_rotation(Quat::from_rotation_z(roll)),
            );
        }
        let t = pose.filter_swap;
        let leave = t < 0.5;
        let u = if leave { 2. * t } else { 2. - 2. * t };
        let side = if leave { -1. } else { 1. };
        let clear = ramp(u, 0.11, 0.47);
        let pass = ramp(u, 0.39, 0.93);
        tray.mul_transform(
            Transform::from_translation(
                vec3(side * 0.87 * pass, 0.075 * clear - 0.12 * pass, 0.19 * pass) * self.k,
            )
            .with_rotation(Quat::from_rotation_z(-side * pass * 0.19)),
        )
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
            Joint::Rear => self.rear(pose.rear),
            Joint::Guard => self.distribution().mul_transform(
                Transform::from_translation(self.guard())
                    .with_rotation(Quat::from_rotation_x(-1.90 * pose.guard.clamp(0., 1.))),
            ),
            Joint::Branch(i) => self.distribution().mul_transform(
                Transform::from_translation(
                    self.branch(i) + Vec3::Y * 0.011 * pose.branch[i].clamp(-1., 1.),
                )
                .with_rotation(Quat::from_rotation_x(-0.78 * pose.branch[i].clamp(-1., 1.))),
            ),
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
            Joint::Filter => self.carrier(pose),
            Joint::Element => self.element(pose),
            Joint::Brush => self
                .carrier(pose)
                .mul_transform(scaled(cooling::brush_at(*self, pose))),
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
    Rear,
    Guard,
    Branch(usize),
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
    Filter,
    Element,
    Brush,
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
        Part::Isolation => anchor(Joint::Door, instruments::isolation(model).0),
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
        Part::Rear => anchor(
            Joint::Rear,
            vec3(
                (l.width - 0.092) * 0.29,
                1.,
                -l.front - 0.024 + pose.rear * 0.037,
            ),
        ),
        Part::Guard => anchor(Joint::Guard, vec3(0., -0.169, 0.003)),
        Part::Branch(i) => anchor(Joint::Branch(i), Vec3::Z * 0.016),
        Part::Inlet => l.distribution().transform_point(vec3(0., 0.354, 0.043)),
        Part::Output => l.distribution().transform_point(vec3(0., 1.165, 0.038)),
        Part::Controller => l.controller() + Vec3::Z * 0.03,
        Part::Fan => l.fan(0) + Vec3::Z * 0.045,
        Part::Filter => anchor(Joint::Filter, Vec3::Z * 0.051 * l.k),
        Part::Pleats(i) => anchor(Joint::Element, l.section(i)),
        Part::FilterMedia => {
            if pose.filter_swap > 0. {
                anchor(Joint::Element, l.section(1))
            } else if pose.filter_sweep.is_some() {
                anchor(Joint::Brush, vec3(0., 0.051, 0.))
            } else {
                anchor(Joint::Filter, vec3(0., 0.014, -0.104) * l.k)
            }
        }
        Part::Rack => l.rack() + Vec3::Z * 0.021,
        Part::Module(i) => anchor(Joint::Module(i), l.module_grip()),
        Part::ModuleCore(i) => anchor(Joint::Core(i), l.core_pull()),
        Part::ModuleControl(i) => anchor(Joint::Control(i), vec3(0., 0.002, 0.)),
    }
}

/// A projected face is easier to catch than a tiny reticle. These local
/// rectangles follow their actual hinges and runners, including on touch.
pub(crate) fn contact(model: usize, pose: &Pose, part: Part) -> Option<[Vec3; 4]> {
    let l = Layout::new(model);
    let k = l.k;
    let (frame, center, x, y) = match part {
        Part::Guard => (
            Joint::Guard,
            vec3(0., -0.16, 0.),
            Vec3::X * (l.span() - 0.074),
            Vec3::Y * 0.042,
        ),
        Part::Branch(i) => (
            Joint::Branch(i),
            vec3(0., 0., 0.015),
            Vec3::X * 0.066,
            Vec3::Y * 0.033,
        ),
        Part::Pleats(i) => (
            Joint::Element,
            l.section(i),
            Vec3::X * (l.width - 0.045 - 0.043 * k) / 3.,
            Vec3::NEG_Z * 0.156 * k,
        ),
        Part::FilterMedia => (
            Joint::Filter,
            vec3(0., 0.013, -0.101) * k,
            Vec3::X * (l.width - 0.045 - 0.04 * k),
            Vec3::NEG_Z * 0.156 * k,
        ),
        Part::Filter => (
            Joint::Filter,
            Vec3::Z * 0.042 * k,
            Vec3::X * (l.width - 0.045),
            Vec3::Y * 0.050 * k,
        ),
        // Include both stamped positions flanking the rocker. Keep the
        // paid core swap on its small grip to prevent buying on a near miss.
        Part::ModuleControl(i) => (
            Joint::Module(i),
            l.module_control(),
            Vec3::X * 0.092 * k,
            Vec3::NEG_Z * 0.056 * k,
        ),
        Part::Module(i) => (
            Joint::Module(i),
            Vec3::Z * 0.016 * k,
            Vec3::X * l.cover_width(),
            Vec3::Y * (l.module_pitch() - 0.006 * k),
        ),
        Part::Fan => (
            Joint::Frame,
            l.fan(0).with_x(0.) + Vec3::Z * 0.031 * k,
            Vec3::X * 0.39 * k,
            Vec3::Y * 0.19 * k,
        ),
        Part::Controller => (
            Joint::Frame,
            l.controller() + Vec3::Z * 0.048 * k,
            Vec3::X * 0.365 * k,
            Vec3::Y * 0.20 * k,
        ),
        _ => return None,
    };
    let t = l.frame(pose, frame);
    Some(
        [(-1., -1.), (1., -1.), (1., 1.), (-1., 1.)]
            .map(|(u, v)| t.transform_point(center + (u * x + v * y) * 0.5)),
    )
}
