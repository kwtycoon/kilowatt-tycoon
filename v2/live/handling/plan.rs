//! Metered strokes and walking paths for one parking orientation. All endpoints
//! are computed from the mounted equipment and vehicle rig. The plug, hands,
//! moving socket cover and driver share this clock, including on disconnection.
use super::{HandlingPose, VisitStep, charger, path::Path, people, traffic};
use bevy::prelude::*;
use kilowatt_tycoon::components::VehicleType;
use std::f32::consts::{FRAC_PI_2, PI};

pub(super) fn ease(t: f32, a: f32, b: f32) -> f32 {
    let u = ((t - a) / (b - a)).clamp(0., 1.);
    u * u * (3. - 2. * u)
}

fn stroke(seat: Transform, travel: f32) -> Transform {
    seat.with_translation(seat.transform_point(Vec3::Z * travel))
}

/// Interpolate at the handle, not the tip. A half turn of the connector
/// should not make the driver's wrist orbit a point out in front of them.
fn swing(a: Transform, b: Transform, u: f32, grip: Vec3) -> Transform {
    let rot = a.rotation.slerp(b.rotation, u);
    let pivot = a.transform_point(grip).lerp(b.transform_point(grip), u);
    Transform::from_translation(pivot - rot * grip).with_rotation(rot)
}

fn facing(origin: Vec3, target: Vec3, hand: f32) -> Transform {
    let aim = target - origin;
    let offset = (hand * 0.09 / aim.xz().length().max(0.12)).asin();
    Transform::from_translation(origin)
        .with_rotation(Quat::from_rotation_y(aim.x.atan2(aim.z) - offset))
}

#[derive(Clone, Copy)]
pub(super) struct Turn {
    yaw: f32,
    progress: f32,
}

impl Turn {
    /// Time left for walking after the driver finishes the turn.
    pub fn advance(&mut self, dt: f32) -> f32 {
        let duration = 0.32 + self.yaw.abs() / 5.2;
        let elapsed = self.progress * duration + dt;
        self.progress = (elapsed / duration).min(1.);
        elapsed - duration
    }
}

pub(in crate::live) struct Plan {
    pub body: Transform,
    pub base: Transform,
    pub model: usize,
    resistance: f32,
    jammed: bool,
    pub(super) kind: VehicleType,
    pub side: f32,
    hand: f32,
    pub(super) stand: Transform,
    rack: Transform,
    port: Transform,
    dock: Transform,
    pub socket: Transform,
    seated: Transform,
    approach: Path,
    carry: Path,
    pub exit: f32,
    pub lift: f32,
    pub take: f32,
    pub cover: f32,
    pub align: f32,
    pub seat: f32,
    pub end: f32,
}

impl Plan {
    /// Borrow the customer's working space after they step towards the door.
    /// The crew's right shoulder is over the grip. Use the fixed pontoon
    /// for the feet even as the hand follows a rolling boat.
    pub(in crate::live) fn service_stance(&self) -> Transform {
        let grip = self
            .seated
            .transform_point(charger::grip(self.model).translation);
        let out = (self.seated.rotation * Vec3::Z).with_y(0.).normalize();
        let along = if self.kind.pulls_through() {
            self.body.rotation * Vec3::Z
        } else {
            self.base.rotation * Vec3::Z
        };
        let mut foot = self.port.translation + out * 0.084 - along * 0.153;
        if self.kind == VehicleType::Speedboat {
            // The skipper can lean over the coping. Keep the worker in the
            // dry walking strip, with room for a forward boot.
            let across = self.body.rotation * Vec3::X;
            foot += across * (1.71 - (foot - self.body.translation).dot(across)).max(0.);
        } else if !self.kind.pulls_through() {
            // The tractor socket is well inboard of its wide drive tyres.
            // Measure the last step from the full track, not the bonnet.
            let across =
                (self.body.rotation * Vec3::X) * out.dot(self.body.rotation * Vec3::X).signum();
            let half = traffic::bounds(self.kind).2 * 0.5;
            let margin = if self.kind == VehicleType::Tractor {
                0.49
            } else {
                0.41
            };
            foot += across * (half + margin - (foot - self.body.translation).dot(across)).max(0.);
        }
        facing(foot, grip, -1.)
    }

    pub fn path_frame(&self, step: VisitStep, metres: f32) -> Option<(Transform, f32, f32)> {
        use VisitStep::*;
        match step {
            Approach | BackToDoor => Some(self.approach.footfall(metres, step == BackToDoor)),
            Carry | ReturnLead => Some(self.carry.footfall(metres, step == ReturnLead)),
            _ => None,
        }
    }

    pub fn new(
        body: Transform,
        kind: VehicleType,
        variant: Option<u32>,
        model: usize,
        base: Transform,
        active_lead: Option<usize>,
    ) -> Self {
        use VehicleType::*;
        let door = traffic::access::door(kind, variant);
        let stand = Transform::from_translation(body.transform_point(door.ground)).with_rotation(
            body.rotation * Quat::from_rotation_y(-door.ground.x.signum() * FRAC_PI_2),
        );
        // Scale the mount position with the coachwork. Lead fittings, human
        // reaches and the last 19 mm of engagement are always physical metres.
        let socket = body
            .mul_transform(traffic::access::inlet(kind, variant))
            .with_scale(Vec3::ONE);
        let local = base.rotation.inverse() * (socket.translation - base.translation);
        let side = match active_lead {
            Some(1) if charger::dual(model) => -1.,
            Some(_) => 1.,
            None => charger::side(model, local),
        };
        let hand = -local.x.signum();
        let dock = base.mul_transform(charger::holster(model, side));
        let grip = charger::grip(model).translation;
        let latch = dock.transform_point(grip);
        let at_rack = base.rotation.inverse() * (latch - base.translation);
        let rack = facing(
            base.transform_point(vec3(
                side * (at_rack.x.abs() + 0.31).min(0.89),
                0.,
                at_rack.z + 0.34,
            )),
            latch,
            hand,
        );

        let seated = charger::seated(socket);
        let handle = seated.transform_point(grip);
        let normal = (socket.rotation * Vec3::Z).with_y(0.).normalize();
        let width = traffic::bounds(kind).2;
        // The tractor's hood is narrower than the tyres next to it. Keep
        // the legs outside the track while reaching across the fender.
        let standoff = (width * 0.5 + 0.117 - (handle - body.translation).dot(normal)).max(0.389);
        // The RV parks parallel to the dispenser. Step toward the door,
        // never through the side of the van, after closing the charge flap.
        let along = body.rotation * Vec3::Z;
        // Crouch aft of the low marine inlet. Leave the space directly
        // below the grip free for the boot and its moving length of cable.
        let step = match kind {
            Speedboat => along * 0.255,
            // Leave clearance for the rider's visor when leaning over the
            // front ski. Centre the feet just ahead of the hand guard.
            Snowmobile => normal * 0.142 - along * 0.105,
            vehicle if vehicle.pulls_through() => along * 0.095,
            _ => base.rotation * Vec3::Z * 0.095,
        };
        let foot = (handle + normal * standoff + step).with_y(0.);
        let port = facing(foot, handle, hand);
        let approach = Path::between(base, stand, rack, width, false, kind.pulls_through());
        let carry = Path::between(base, rack, port, width, true, kind.pulls_through());
        let exit = match kind {
            Scooter | Motorcycle => 1.90,
            Bus => 4.1,
            Snowmobile => 2.18,
            Speedboat => 2.74,
            CamperVan => 2.94,
            HaulTruck => 5.36,
            Excavator | WheelLoader | Bulldozer => 4.25,
            Semi | Firetruck | Tractor => 2.94,
            _ => 2.25,
        };
        // Brief still intervals let the hands take weight before the pull and
        // release the latch after insertion. The inverse sequence is also valid.
        let kwt_engine::handling::Timing {
            lift,
            take,
            cover,
            align,
            seat,
            end,
            ..
        } = kwt_engine::handling::Timing::new(exit, approach.duration, carry.duration);
        Self {
            body,
            base,
            model,
            resistance: 0.,
            jammed: false,
            kind,
            side,
            hand,
            stand,
            rack,
            port,
            dock,
            socket,
            seated,
            approach,
            carry,
            exit,
            lift,
            take,
            cover,
            align,
            seat,
            end,
        }
    }

    /// Freeze this visit's resistance when the driver takes the lead.
    /// Energy delivered later may change its surface and power limit, but
    /// cannot retroactively move a hand, panel or the plug itself.
    pub fn set_condition(&mut self, wear: f32) {
        self.resistance = ease(wear, 0.36, 1.);
        self.seat = self.align + 0.61 + 0.34 * self.resistance;
        self.end = self.seat + 1.54;
    }

    /// When a parked vehicle comes back into view its final body transform
    /// can change both walking distances. Preserve the current stroke,
    /// including which pull the customer is on, independently of the walk.
    pub fn resume(&mut self, old: &Self, cursor: f32) -> f32 {
        self.resistance = old.resistance;
        self.jammed = old.jammed;
        self.seat = self.align + (old.seat - old.align);
        self.end = self.seat + (old.end - old.seat);
        if cursor >= old.end {
            return self.end;
        }
        let mut start = 0.;
        let mut next_start = 0.;
        for (end, next_end) in [
            (old.exit, self.exit),
            (old.lift, self.lift),
            (old.take, self.take),
            (old.cover, self.cover),
        ] {
            if cursor < end {
                let progress = (cursor - start) / (end - start);
                return next_start + progress * (next_end - next_start);
            }
            start = end;
            next_start = next_end;
        }
        self.cover + (cursor - old.cover)
    }

    /// Make room for a pair of failed pulls between pressing the latch
    /// and extracting the nose. Move every seated time by the same amount
    /// so the driver's current pose, cable length and meter stay unchanged.
    pub fn catch_latch(&mut self, cursor: &mut f32) {
        if self.jammed || *cursor < self.seat {
            return;
        }
        self.jammed = true;
        let extra = Self::RETRIES + 0.34 * (1. - self.resistance);
        self.resistance = 1.;
        self.seat += extra;
        self.end += extra;
        *cursor += extra;
    }

    pub(super) fn hold_at(&self) -> f32 {
        self.seat - Self::RETRIES
    }

    pub(super) fn loose_fit(&self) -> bool {
        self.resistance >= ease(kilowatt_tycoon::components::LeadWear::URGENT, 0.36, 1.)
    }

    /// Halfway through the slow 29 mm stroke the long earth pin has
    /// just met its sleeve. The pilot is still clear. A worn plug can
    /// bind here, before the latch drops or any energy is requested.
    pub(super) fn retry_mark(&self) -> f32 {
        (self.align + 0.367).midpoint(self.seat - 0.05)
    }

    const RETRIES: f32 = 1.26;
    // After the catch clears the handle springs out of the detent. Keep
    // the nose supported by the socket until the driver takes its weight.
    pub(super) const FREE_PLAY: f32 = 0.010;

    /// Separate the free approach from the last few millimetres inside
    /// the throat. A sticky release has a short tug and elastic return
    /// before the contacts part. It never rocks the nose through a pin.
    fn stroke_at(&self, t: f32, returning: bool) -> (f32, f32) {
        let a = self.align;
        let clearance = 0.148 * (1. - ease(t, a + 0.067, a + 0.487));
        let e = self.seat - t;
        if returning && self.jammed {
            if t > self.hold_at() {
                // Unload the hook, pull and let it spring back. Keep the
                // contacts inside the socket through both attempts.
                let pull = |a: f32, b: f32, c: f32, d: f32| ease(e, a, b) * (1. - ease(e, c, d));
                let strain = 0.79 * pull(0.04, 0.22, 0.24, 0.44) + pull(0.56, 0.81, 0.88, 1.09);
                return (0.0029 * strain, strain);
            }
            let pull = 1. - ease(t, a + 0.367, a + 0.56);
            return (clearance + Self::FREE_PLAY.lerp(0.029, pull), 0.);
        }
        let bind = self.resistance;
        let inside = if returning {
            let tug = ease(e, 0.042, 0.176) * (1. - ease(e, 0.176, 0.272));
            0.0024 * bind * tug + 0.029 * (1. - ease(t, a + 0.367, a + 0.56))
        } else {
            0.029 * (1. - ease(t, a + 0.367, self.seat - 0.05))
        };
        let tense = if returning {
            bind * (ease(e, 0.012, 0.158) - ease(e, 0.188, 0.34))
        } else {
            -(0.23 + 0.77 * bind) * ease(t, a + 0.36, a + 0.49) * ease(e, 0.028, 0.14)
        };
        (clearance + inside, tense)
    }

    pub fn pins_clear(&self, t: f32) -> bool {
        // Wait for the longest pin (PE) to leave its well before releasing
        // a worn connector into service.
        t < self.seat && self.stroke_at(t, true).0 >= charger::pin_reach(2)
    }

    pub(super) fn turn_back(&self, t: f32) -> Option<Turn> {
        let stride = if (self.exit..self.lift).contains(&t) {
            (&self.approach, t - self.exit)
        } else if (self.take..self.cover).contains(&t) {
            (&self.carry, t - self.take)
        } else {
            return None;
        };
        let from = stride.0.sample(stride.1, false).root;
        let to = stride.0.sample(stride.1, true).root;
        let target = from.rotation.inverse() * to.rotation * Vec3::Z;
        let mut yaw = target.x.atan2(target.z);
        if yaw.abs() < 0.035 {
            return None;
        }
        // When either direction is equally short, face the clear aisle
        // halfway through. A turn into the car would drag the plug across it.
        if yaw.abs() > PI - 0.12 {
            let midpoint = from.rotation * Quat::from_rotation_y(yaw * 0.5) * Vec3::Z;
            let island = self.base.rotation.inverse() * (from.translation - self.base.translation);
            let away = if island.z < 1. {
                self.base.rotation * Vec3::Z
            } else {
                let right = self.body.rotation * Vec3::X;
                right * right.dot(from.translation - self.body.translation).signum()
            };
            if midpoint.dot(away) < 0. {
                yaw -= 2. * PI * yaw.signum();
            }
        }
        Some(Turn { yaw, progress: 0. })
    }

    pub(super) fn turning(&self, t: f32, turn: &Turn) -> HandlingPose {
        let outgoing = self.sample(t, false);
        let incoming = self.sample(t, true);
        let u = turn.progress;
        let mut pose = if u < 0.5 { outgoing } else { incoming };
        let at = |k: f32| {
            outgoing
                .root
                .with_rotation(outgoing.root.rotation * Quat::from_rotation_y(turn.yaw * k))
        };
        // Arrest the walking cycle, then take two small pairs of steps.
        // Each shoe has a planted interval and never crosses the other.
        pose.action.walk *= 1. - ease(u.min(1. - u), 0., 0.15);
        let k = ease(u, 0.15, 0.85);
        pose.root = at(k);
        if (0.15..0.85).contains(&u) {
            let start = if k < 0.5 { 0. } else { 0.5 };
            pose.action.shuffle = Some((at(start), at(start + 0.5), (k - start) * 2.));
            pose.action.neighbors = None;
        }
        if t >= self.take {
            // Interpolate the carried load in chest space. A world-space
            // chord between the two grips would go through the driver.
            let local = |p: HandlingPose| {
                let inv = p.root.rotation.inverse();
                Transform::from_translation(inv * (p.plug.translation - p.root.translation))
                    .with_rotation(inv * p.plug.rotation)
            };
            let grip = charger::grip(self.model);
            pose.plug = pose.root.mul_transform(swing(
                local(outgoing),
                local(incoming),
                k,
                grip.translation,
            ));
            pose.action.grip = Some(pose.plug.mul_transform(grip));
            if pose.action.support.is_some() {
                pose.action.support = Some(pose.plug.mul_transform(charger::brace(self.model)));
            }
            let ahead = pose.root.transform_point(vec3(0., 0.72, 2.24));
            let gaze = outgoing
                .action
                .gaze
                .unwrap()
                .lerp(incoming.action.gaze.unwrap(), k);
            pose.action.gaze = Some(gaze.lerp(ahead, 4. * k * (1. - k)));
        }
        pose.step = incoming.step;
        pose
    }

    fn aside(&self) -> Transform {
        let grip = charger::grip(self.model).translation;
        let y = (self.socket.translation.y + 0.035).clamp(0.655, 0.95);
        // The skipper is crouched here, so carry the boot past the knee.
        let reach = if self.kind == VehicleType::Speedboat {
            0.337
        } else {
            0.204
        };
        let pivot = self.port.transform_point(vec3(self.hand * 0.30, y, reach));
        let rot = self.port.rotation
            * Quat::from_rotation_y(PI + self.hand * 0.56)
            * Quat::from_rotation_x(-0.42)
            * Quat::from_rotation_z(self.hand * 0.175);
        Transform::from_translation(pivot - rot * grip).with_rotation(rot)
    }

    /// One berth frame drives the soles and rack. The hull's measured
    /// displacement takes over at the hatch so the hand, contacts and cable
    /// keep the same rigid alignment even as the boat rolls under them.
    pub fn follow_hull(&self, frame: &mut HandlingPose, body: Transform, t: f32) {
        frame.body = body;
        let weight = ease(t, self.cover - 0.43, self.cover);
        if weight <= 0. {
            return;
        }
        let delta = body.rotation * self.body.rotation.inverse();
        let displaced = |p: Vec3| body.translation + delta * (p - self.body.translation);
        let plug = &mut frame.plug;
        plug.translation = plug.translation.lerp(displaced(plug.translation), weight);
        plug.rotation = plug.rotation.slerp(delta * plug.rotation, weight);
        let action = &mut frame.action;
        if let Some((p, _)) = &mut action.hatch {
            *p = displaced(*p);
        }
        if let Some(p) = &mut action.gaze {
            *p = p.lerp(displaced(*p), weight);
        }
        if action.grip.is_some() {
            action.grip = Some(plug.mul_transform(charger::grip(self.model)));
        }
        if action.support.is_some() {
            action.support = Some(plug.mul_transform(charger::brace(self.model)));
        }
    }

    pub fn sample(&self, t: f32, returning: bool) -> HandlingPose {
        use VisitStep::*;
        let t = t.clamp(0., self.end);
        let mut action = people::ServiceAction {
            model: self.model,
            left: self.hand > 0.,
            pier: (self.kind == VehicleType::Speedboat).then_some(self.body),
            ..default()
        };
        let mut root = self.stand;
        let mut plug = self.dock;
        let mut board = None;
        let mut door = 0.;
        let opening = t - self.cover;
        let lid = ease(opening, 0.53, 1.02);
        // The nose stops 50 ms before the seated handoff. Let the
        // hook drop behind the catch before the visit can draw power.
        let latch = ease(t, self.lift - 0.13, self.lift + 0.03)
            * (1. - ease(t, self.take - 0.025, self.take + 0.112))
            + ease(t, self.align - 0.115, self.align + 0.038)
                * (1. - ease(t, self.seat - 0.05, self.seat));
        let step;
        if t <= self.exit {
            let u = t / self.exit;
            board = Some(u);
            if !matches!(
                self.kind,
                VehicleType::Scooter
                    | VehicleType::Motorcycle
                    | VehicleType::Snowmobile
                    | VehicleType::Speedboat
            ) {
                door = people::door_open(self.kind, u);
            }
            step = if returning { Board } else { Exit };
        } else if t < self.lift {
            let stride = self.approach.sample(t - self.exit, returning);
            root = stride.root;
            action.metres = stride.metres;
            action.walk = stride.walk;
            action.neighbors = Some(stride.neighbors);
            action.reach = ease(t, self.lift - 0.51, self.lift - 0.04);
            step = if returning { BackToDoor } else { Approach };
        } else if t < self.take {
            root = self.rack;
            action.reach = 1.;
            plug = stroke(
                self.dock,
                0.148 * ease(t, self.lift + 0.035, self.take - 0.026),
            );
            step = if returning { Dock } else { Lift };
        } else if t < self.cover {
            let stride = self.carry.sample(t - self.take, returning);
            root = stride.root;
            action.metres = stride.metres;
            action.walk = stride.walk;
            action.neighbors = Some(stride.neighbors);
            action.reach = 1.;
            let grip = charger::grip(self.model).translation;
            let stride = (stride.metres * 9.).sin() * 0.014 * stride.walk;
            let grip_at = root.transform_point(vec3(self.hand * 0.101, 1.05 + stride, 0.34));
            let rot = root.rotation
                * Quat::from_rotation_y(PI)
                * Quat::from_rotation_x(0.135)
                * Quat::from_rotation_z(self.hand * 0.12);
            let held = Transform::from_translation(grip_at - rot * grip).with_rotation(rot);
            let clear = swing(
                stroke(self.dock, 0.148),
                held,
                ease(t, self.take, self.take + 0.39),
                grip,
            );
            plug = swing(
                clear,
                self.aside(),
                ease(t, self.cover - 0.48, self.cover),
                grip,
            );
            // A quick turn out of a tight holster can otherwise drag the
            // pivot into a sleeve. Constrain the hand, keeping the nose rigid.
            let forward = root.rotation * Vec3::Z;
            let depth = (plug.transform_point(grip) - root.translation).dot(forward);
            plug.translation += forward * (0.216 - depth).max(0.);
            step = if returning { ReturnLead } else { Carry };
        } else if t < self.align {
            root = self.port;
            action.reach = 1.;
            let finger = ease(opening, 0.11, 0.52) * (1. - ease(opening, 1.035, 1.39));
            if finger > 0. {
                action.hatch = Some((traffic::access::hatch(self.socket, lid, self.kind), finger));
            }
            // The outer hand stays on the grip while the other opens the
            // cover. Only then lift the nose into the inlet's keyed axis.
            plug = swing(
                self.aside(),
                stroke(self.seated, 0.177),
                ease(opening, 1.085, 1.64),
                charger::grip(self.model).translation,
            );
            // Sight the key with a small wrist roll while still clear
            // of the bodywork. Rotate about the handle. From alignment
            // onwards the nose can move only along the socket axis.
            let sight = ease(opening, 1.11, 1.41) * (1. - ease(opening, 1.41, 1.64));
            if sight > 0. {
                let grip = charger::grip(self.model).translation;
                let pivot = plug.transform_point(grip);
                plug.rotation *= Quat::from_rotation_z(0.103 * self.hand * sight)
                    * Quat::from_rotation_x(0.045 * sight);
                plug.translation = pivot - plug.rotation * grip;
            }
            step = if returning { CloseCover } else { OpenCover };
        } else if t < self.seat {
            root = self.port;
            action.reach = 1.;
            let (travel, effort) = self.stroke_at(t, returning);
            plug = stroke(self.seated, travel);
            action.effort = effort;
            step = if returning { Extract } else { Insert };
        } else {
            plug = self.seated;
            let u = t - self.seat;
            let shift = ease(u, 0.49, 1.34);
            let along = if self.kind.pulls_through() {
                self.body.rotation * Vec3::Z
            } else {
                self.base.rotation * Vec3::Z
            };
            let out = (self.seated.rotation * Vec3::Z).with_y(0.).normalize();
            let clearance = if self.kind.footprint_length_tiles() > 1 {
                0.024
            } else {
                0.074
            };
            let rest = self.port.translation + along * 0.67 + out * clearance;
            let heading = facing(rest, self.seated.translation, 0.);
            root = Transform::from_translation(self.port.translation.lerp(rest, shift))
                .with_rotation(self.port.rotation.slerp(heading.rotation, shift));
            action.reach = 1. - ease(u, 0.08, 0.48);
            action.shuffle = Some((self.port, heading, shift));
            action.walk = (shift * PI).sin().max(0.) * 0.84;
            action.metres =
                if returning { 1. - shift } else { shift } * rest.distance(self.port.translation);
            if matches!(
                self.kind,
                VehicleType::Scooter | VehicleType::Motorcycle | VehicleType::Snowmobile
            ) {
                action.gaze = Some(self.seated.translation);
            }
            action.wait = ease(u, 0.95, 1.54);
            step = if t >= self.end && !returning {
                Waiting
            } else if returning {
                Retrieve
            } else {
                StepAway
            };
        }
        if action.reach > 0. {
            let grip = plug.mul_transform(charger::grip(self.model));
            action.grip = Some(grip);
            if self.model != 1 {
                action.support = Some(plug.mul_transform(charger::brace(self.model)));
                let free = ease(opening, -0.28, 0.11) * (1. - ease(opening, 1.39, 1.62));
                action.assist = ease(action.reach, 0.19, 0.99) * (1. - free);
            }
            let ahead = root.transform_point(vec3(0., 0.72, 2.24));
            action.gaze = Some(
                grip.translation
                    .lerp(ahead, ease(t, self.take + 0.45, self.take + 0.80))
                    .lerp(
                        self.seated.translation,
                        ease(t, self.cover - 0.95, self.cover - 0.58),
                    ),
            );
        }
        HandlingPose {
            body: self.body,
            bounds: traffic::bounds(self.kind),
            side: self.side,
            root,
            plug,
            board,
            door,
            lid,
            latch,
            caught: false,
            rescue: None,
            action,
            step,
        }
    }
}
