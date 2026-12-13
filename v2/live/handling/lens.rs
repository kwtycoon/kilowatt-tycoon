//! Camera blocking for a single visit, expressed in the bay's own axes.
//! This uses the previous rendered pose just like ordinary vehicle tracking.
use super::{
    Handling, HandlingPose, VisitStep,
    plan::{Plan, ease},
};
use crate::live::Orbit;
use bevy::prelude::*;

impl Handling {
    pub(in crate::live) fn meter(&self, id: Entity, elapsed: f32, fit: f32) -> Option<Orbit> {
        let plan = &self.visits.get(&id)?.plan;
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

impl Plan {
    pub(super) fn camera(&self, frame: &HandlingPose, t: f32, fit: f32) -> Orbit {
        let axis = self.base.rotation * Vec3::Z;
        let right = self.base.rotation * Vec3::X;
        let center = frame.root.translation;
        let offset = center - self.base.translation;
        let door_side = -(frame.root.rotation * Vec3::Z);
        // Keep the dolly on a continuous arc for the cross-bumper walk.
        let side = right * (offset.dot(right) / 0.95).clamp(-1., 1.);
        let handle = frame
            .plug
            .transform_point(super::charger::grip(frame.action.model).translation);
        let chest = center + Vec3::Y * 1.13;
        let weight = ease(t, self.cover - 1.51, self.cover - 0.14);
        let at_dock = ease(t, self.lift - 1.50, self.lift - 0.20)
            * (1. - ease(t, self.take + 0.15, self.take + 1.11));
        let at_car = ease(t, self.cover - 1.36, self.cover + 0.06)
            * (1. - ease(t, self.seat + 0.38, self.end - 0.03));
        let (focus, distance, pitch, direction) =
            if matches!(frame.step, VisitStep::Board | VisitStep::Exit) {
                let heavy = frame.bounds.2 > 2.22;
                let y = if heavy { 1.22 } else { 0.91 };
                let rear = frame.body.rotation * Vec3::Z;
                (
                    center - door_side * 0.25 + Vec3::Y * y,
                    if heavy { 5.25 } else { 3.87 },
                    0.24,
                    door_side * 0.9 + rear * 0.68,
                )
            } else {
                // An eye just inside the aisle can see the front of the grip,
                // even with a van in the next bay. Widen for the walk and tighten
                // on the two actual mating strokes.
                let unit = axis - right * frame.side * 0.22;
                let inlet = side * 0.51 + axis * 0.91;
                let walking = side * 0.89 + axis * 0.32;
                let near_unit = ease(offset.dot(axis), 2.01, 0.80);
                let direction = walking.lerp(unit, near_unit).lerp(inlet, weight);
                let action = at_dock.max(at_car);
                let aim = center + Vec3::Y * 0.96;
                let fitting = self.socket.translation.lerp(handle, 0.53);
                let detail = if at_car > at_dock {
                    chest.lerp(fitting, 0.71)
                } else {
                    chest.lerp(handle, 0.69)
                };
                let wait = ease(t, self.seat + 0.36, self.end);
                let aim = aim.lerp(frame.plug.translation, 0.38 * wait);
                let distance = (4.38 - 0.49 * near_unit) * (1. - action)
                    + action * if at_car > at_dock { 2.15 } else { 2.09 };
                // Dolly along the panel as the cover opens, leaving a
                // view through the gap between the hand and the inlet.
                // The same move holds on a stuck latch until it releases.
                let stroke = ease(t, self.cover + 0.60, self.align + 0.03)
                    * (1. - ease(t, self.seat + 0.07, self.seat + 0.84));
                let dock = ease(t, self.lift - 0.88, self.lift - 0.05)
                    * (1. - ease(t, self.take, self.take + 0.67));
                let grip = frame.plug.translation.lerp(handle, 0.65);
                let focus = aim
                    .lerp(detail, action)
                    .lerp(fitting + Vec3::Y * 0.046, 0.92 * stroke)
                    .lerp(grip + Vec3::Y * 0.066, 0.78 * dock);
                let mut direction = direction
                    .lerp(axis + side * 0.22, stroke)
                    .lerp(axis + right * frame.side * 0.18, dock);
                // A tall cab fills the space behind the driver. Track along
                // a tangent to the nearest bumper until the lens can fit
                // between it and the holster. Stay in the same aisle even
                // if the walk crosses to the opposite side of the cabinet.
                if frame.bounds.2 > 2. && t < self.cover {
                    let origin = if t < self.take {
                        self.stand
                    } else {
                        self.socket
                    };
                    let aisle = right
                        * (origin.translation - self.base.translation)
                            .dot(right)
                            .signum();
                    let (nose, tail, width) = frame.bounds;
                    let length = (frame.body.rotation * Vec3::Z).dot(axis);
                    let front = (frame.body.translation - focus).dot(axis)
                        + (length * nose).min(length * tail);
                    let edge = width * 0.5 + 0.24 - (focus - frame.body.translation).dot(aisle);
                    let tangent = edge.atan2((front - 0.24).max(0.20));
                    let angle = direction.dot(aisle).atan2(direction.dot(axis));
                    let hold = ease(front, -0.38, 0.31) * (1. - ease(dock, 0.54, 1.));
                    let yaw = angle.lerp(angle.max(tangent), hold);
                    direction = axis * yaw.cos() + aisle * yaw.sin();
                }
                let low = self.socket.translation.y < 0.72;
                let close = if low { 1.07 } else { 1.22 };
                let pitch = 0.28 + at_car * 0.07;
                (
                    focus,
                    distance.lerp(close, stroke).lerp(1.61, dock),
                    pitch.lerp(if low { 0.24 } else { 0.32 }, stroke),
                    direction,
                )
            };
        Orbit {
            focus,
            distance,
            pitch,
            yaw: direction.x.atan2(direction.z),
            fit,
        }
    }
}
