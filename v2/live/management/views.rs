//! Inspection lenses in metres from the cabinet, with +Z into the bay.
//! The reel and inlet can be on opposite sides, especially with AC.
use super::{Orbit, equipment, inspect::Command};
use crate::live::{charger, handling::Handling};
use bevy::prelude::*;
use equipment::lead::Suspension;

#[derive(Clone, Copy)]
pub(in crate::live) struct Detail {
    pub unit: Entity,
    pub prior: Orbit,
    pub view: View,
}

#[derive(Clone, Copy)]
pub(in crate::live) enum View {
    Meter,
    Cable {
        side: f32,
        length: f32,
        moving: bool,
    },
}

impl View {
    pub fn button(self) -> Command {
        match self {
            Self::Meter => Command::Meter,
            Self::Cable { .. } => Command::Cable,
        }
    }
}

pub(in crate::live) struct Bay {
    pub base: Transform,
    pub model: usize,
    pub side: f32,
    pub socket: Option<Vec3>,
    pub suspension: Suspension,
    pub plug: Vec3,
}

impl Bay {
    pub fn new(
        unit: Entity,
        base: Transform,
        model: usize,
        resting_head: usize,
        suspension: Suspension,
        handling: &Handling,
    ) -> Self {
        let local = |p: Vec3| base.rotation.inverse() * (p - base.translation);
        let (side, plug) = if let Some((_, motion)) = handling.deployment(unit) {
            (motion.side, local(motion.plug.translation))
        } else {
            let side = if resting_head == 1 { -1. } else { 1. };
            (side, charger::holster(model, side).translation)
        };
        Self {
            base,
            model,
            side,
            socket: handling.socket(unit).map(local),
            suspension,
            plug,
        }
    }

    fn horizontal(&self, forward: f32) -> Vec3 {
        let heading = match self.socket {
            // Alongside heavy machinery, look down the walk from the
            // charger side. A line through the bed would hide the inlet.
            Some(inlet) if self.suspension == Suspension::Gantry => {
                vec3(inlet.x.signum(), 0., -0.33)
            }
            // Looking slightly back at the dispenser separates the handle
            // from the wheel hub and shows the face of the cabinet.
            Some(inlet) => vec3(inlet.x.signum(), 0., forward),
            // A truck may already be parked before the handoff begins.
            // Keep the retracted view inside the two-metre walkway, too.
            None if self.suspension == Suspension::Gantry => vec3(self.side, 0., 0.112),
            None => vec3(self.side, 0., 0.84),
        };
        heading.normalize()
    }

    fn yaw(&self, horizontal: Vec3) -> f32 {
        let view = self.base.rotation * horizontal;
        view.x.atan2(view.z)
    }

    pub fn focus(&self, canopy: bool, fit: f32) -> Orbit {
        let z = self.socket.map_or(1.8, |p| (p.z * 0.55).clamp(1.42, 1.8));
        Orbit {
            focus: self.base.transform_point(vec3(0., 1., z)),
            distance: 11.4,
            yaw: self.yaw(self.horizontal(0.47)),
            pitch: if canopy { 0.225 } else { 0.405 },
            fit,
        }
    }

    pub fn cable(
        &self,
        unit: Entity,
        reels: &equipment::lead::Leads,
        camera: &Camera,
        fit: f32,
    ) -> (Orbit, View) {
        let live = reels.points(unit, self.side);
        let line = live
            .copied()
            .unwrap_or_else(|| charger::retracted(self.model, self.side));
        let length = line.windows(2).map(|p| p[0].distance(p[1])).sum();
        let aspect = camera.sub_camera_view.as_ref().map_or(1.6, |view| {
            view.full_size.x as f32 / view.full_size.y.max(1) as f32
        });
        let shot = self.profile(&line, aspect, fit);
        (
            shot,
            View::Cable {
                side: self.side,
                length,
                moving: live.is_some(),
            },
        )
    }

    /// Fit the actual line, not just its two endpoints: a free bight
    /// near the floor is often the nearest part of the entire assembly.
    pub(in crate::live) fn profile(
        &self,
        line: &[Vec3; charger::NODES],
        aspect: f32,
        fit: f32,
    ) -> Orbit {
        let size = charger::size(self.model);
        let end = self.socket.unwrap_or(self.plug);
        let pitch: f32 = if self.socket.is_some() { 0.575 } else { 0.285 };
        let horizontal = self.horizontal(0.62);
        let ray = horizontal * pitch.cos() + Vec3::Y * pitch.sin();
        let right = Vec3::Y.cross(horizontal);
        let up = ray.cross(right);
        let landmarks = [
            Vec3::ZERO,
            Vec3::Y * size.height,
            self.suspension.pin(self.model, self.side),
            self.plug,
            end,
        ];
        let points = || line.iter().chain(&landmarks).copied();
        let (mut lo, mut hi) = (Vec2::splat(f32::MAX), Vec2::splat(f32::MIN));
        let project = |p: Vec3| vec2(p.dot(right), p.dot(up));
        for p in points() {
            let screen = project(p);
            lo = lo.min(screen);
            hi = hi.max(screen);
        }
        // Give the hanging section a little more room in the foreground.
        let mid = lo.midpoint(hi) - Vec2::Y * if self.socket.is_some() { 0.08 } else { 0. };
        let focus = right * mid.x + up * mid.y + ray * end.dot(ray) * 0.5;
        let tangent = (0.63_f32 * 0.5).tan();
        let mut distance = 2.35_f32;
        for p in points() {
            let offset = p - focus;
            let s = project(offset).abs();
            let extent = (s.x / aspect).max(s.y);
            distance = distance.max(offset.dot(ray) + (extent + 0.102) / (0.86 * tangent));
        }
        Orbit {
            yaw: self.yaw(horizontal),
            focus: self.base.transform_point(focus),
            pitch,
            distance,
            fit,
        }
    }
}
