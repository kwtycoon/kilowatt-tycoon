//! Camera blocking for a single visit, expressed in the bay's own axes.
//! This uses the previous rendered pose just like ordinary vehicle tracking.
use super::{
    Handling, HandlingPose, charger,
    plan::{Plan, ease},
};
use crate::live::Orbit;
use bevy::prelude::*;

impl Handling {
    /// Keep the inspector on the inlet side even before the plug leaves
    /// its holster. A single-ended unit can feed either side of a vehicle.
    pub(in crate::live) fn socket(&self, unit: Entity) -> Option<Vec3> {
        let (id, _) = self.deployment(unit)?;
        Some(self.visits.get(&id)?.plan.socket.translation)
    }

    pub(in crate::live) fn meter(&self, id: Entity, elapsed: f32, fit: f32) -> Option<Orbit> {
        let plan = &self.visits.get(&id)?.plan;
        if plan.kind == kilowatt_tycoon::components::VehicleType::Speedboat {
            // Follow the whole connection. The shore pedestal, air gap,
            // floating deck and moorings should all read in one shot.
            let focus = vec3(0.24, 0.45, 4.24);
            let t = ease(elapsed, 1.25, 5.36);
            let eye = focus + vec3(8.28 + t * 0.77, 5.9 - t * 1.56, 3.67 - t * 1.62);
            return Some(Shot { focus, eye }.orbit(plan.base, fit));
        }
        let t = ease(elapsed, 0.25, 3.1);
        Some(crate::live::equipment::meter_view(
            plan.base, plan.model, plan.side, t, fit,
        ))
    }

    pub(in crate::live) fn close(&self, id: Entity, fit: f32) -> Option<Orbit> {
        let frame = self.get(id)?;
        let visit = self.visits.get(&id)?;
        Some(visit.plan.camera(frame, visit.cursor, fit))
    }
}

// Work in the charger frame, in metres above the road. Interpolate
// *positions*, not the two headings. A heading blend between the aisles
// takes the eye right through the nose of the vehicle.
#[derive(Clone, Copy)]
struct Shot {
    focus: Vec3,
    eye: Vec3,
}

impl Shot {
    fn blend(self, target: Self, weight: f32) -> Self {
        Self {
            focus: self.focus.lerp(target.focus, weight),
            eye: self.eye.lerp(target.eye, weight),
        }
    }

    fn orbit(self, base: Transform, fit: f32) -> Orbit {
        let ray = base.rotation * (self.eye - self.focus);
        Orbit {
            focus: base.translation.with_y(0.) + base.rotation * self.focus,
            distance: ray.length(),
            pitch: ray.y.atan2(ray.xz().length()),
            yaw: ray.x.atan2(ray.z),
            fit,
        }
    }
}

impl Plan {
    pub(super) fn camera(&self, frame: &HandlingPose, t: f32, fit: f32) -> Orbit {
        let inverse = self.base.rotation.inverse();
        let local = |v: Vec3| inverse * (v - self.base.translation.with_y(0.));
        let stand = local(self.stand.translation);
        let root = local(frame.root.translation);
        let inlet = local(self.socket.translation);
        let plug = local(frame.plug.translation);
        // Bias framing down the handle. Even on a low port the tail and
        // first bend of flexible cable should stay below the customer's hand.
        let tail = local(frame.plug.transform_point(charger::tail(self.model)));
        let handle = plug.lerp(tail, 0.54);
        let dock = self
            .base
            .mul_transform(charger::holster(self.model, frame.side));
        let hanger = local(dock.transform_point(charger::grip(self.model).translation));
        let (nose, rear, width) = frame.bounds;
        let heading = (inverse * frame.body.rotation * Vec3::Z).z;
        let bumper = local(frame.body.translation).z + (nose * heading).min(rear * heading);
        let outward = t >= self.lift;
        let aisle = if outward { inlet.x } else { stand.x }.signum();
        let half = 0.5 * width;

        // The cut between stepping out and walking used to rotate the
        // lens instantly. Keep the stand mark fixed as the driver turns.
        let parallel = self.kind == kilowatt_tycoon::components::VehicleType::CamperVan;
        let door = if parallel {
            // The side door faces the dispenser. Look along the walkway
            // from the bonnet, clear of both the sliding step and the roof.
            Shot {
                focus: stand + vec3(0.37, 1.12, 0.35),
                eye: stand + vec3(3.42, 2.48, -1.49),
            }
        } else {
            Shot {
                focus: stand
                    + vec3(
                        -stand.x.signum() * 0.23,
                        if width > 2.22 { 1.21 } else { 0.94 },
                        0.,
                    ),
                eye: stand + vec3(stand.x.signum() * 2.54, 2.96, heading * 2.45),
            }
        };
        let leave = ease(t, self.exit + 0.03, self.exit + 1.18);

        // Track in the clear strip across the bumper. Only move down an
        // aisle after both the person and the lens have cleared the corner.
        // A high outside shoulder allows for a car in the very next bay.
        let round = ease(root.x * aisle - half, -0.11, 0.24) * ease(root.z - bumper, -0.56, 0.52);
        let tracking = root.with_y(0.98);
        let walk = Shot {
            focus: if outward {
                tracking.lerp(handle, 0.36)
            } else {
                tracking
            },
            eye: if parallel {
                vec3(3.48, 2.48, 1.38)
            } else {
                vec3(
                    aisle * (3.05 + 0.63 * round),
                    2.61 + 0.17 * round,
                    (bumper - 0.51).lerp(root.z + 0.83, round),
                )
            },
        };

        // The shoulder stands *outside* the holster. Shoot from just
        // inside its tangent so the entire grip is visible while the
        // hand pulls across the frame. Keep this mark through side changes.
        let unit = Shot {
            focus: handle + Vec3::Y * 0.013,
            eye: hanger + vec3(-frame.side * 0.176, 0.454, 1.393),
        };
        let rack = ease(t, self.lift - 1.53, self.lift - 0.19)
            * (1. - ease(t, self.take + 0.025, self.take + 1.39));
        let mut shot = door.blend(walk, leave).blend(unit, rack);
        // Pull back as the driver turns with the plug. Otherwise we pass
        // straight over the handle, hiding the cable behind the hands.
        // Begin the arc only once the lens is outside the bumper.
        if outward && !parallel {
            let clearance = ease(shot.eye.x * aisle - half, 0., 0.88);
            shot.eye.z += 2.18 * rack * (1. - rack) * clearance;
        }

        // Slide along the charging side *from the cabinet*. Both hands,
        // the seated cable and the port are then in front of the driver,
        // who steps away towards +Z. The same path plays in reverse.
        let closing = ease(t, self.cover - 1.39, self.cover + 0.42);
        let stroke = ease(t, self.cover + 0.68, self.align)
            * (1. - ease(t, self.seat + 0.075, self.seat + 0.91));
        let waiting = ease(t, self.seat + 0.28, self.end);
        let port = fitting(inlet, handle, root, half, stroke, waiting);
        shot.blend(port, closing).orbit(self.base, fit)
    }
}

fn fitting(inlet: Vec3, handle: Vec3, root: Vec3, half: f32, stroke: f32, waiting: f32) -> Shot {
    let side = inlet.x.signum();
    let low = inlet.y < 0.72;
    let grip = inlet.lerp(handle, 0.7);
    let opening = Shot {
        focus: grip.lerp(root.with_y(1.04), 0.27),
        eye: inlet + vec3(side * 1.11, 0.824, -1.72),
    };
    let close = Shot {
        focus: grip - Vec3::Y * 0.014,
        // Keep the lens outside mirrors and wide tractor tyres. On the
        // scooter, slide into the gap below the lid and inside the knee.
        eye: vec3(
            side * if half < 0.5 && low {
                inlet.x.abs() + 0.26
            } else {
                (inlet.x.abs() + 0.52).max(half + 0.31)
            },
            inlet.y + if low { 0.146 } else { 0.274 },
            inlet.z - if low { 1.018 } else { 1.085 },
        ),
    };
    // Broaden into a side view as the driver steps back, separating
    // the cable's sweep from the tyre and running board behind it.
    let hold = Shot {
        focus: grip.lerp(root.with_y(1.04), 0.38) - Vec3::Z * 0.125,
        eye: vec3(
            side * (inlet.x.abs() + 2.95).min(3.78),
            2.62,
            inlet.z - 1.24,
        ),
    };
    opening.blend(close, stroke).blend(hold, waiting)
}

#[cfg(test)]
mod tests;
