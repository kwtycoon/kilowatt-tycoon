//! A single pair of hands owns the plug at any instant. The service clock
//! starts only once the worker has physically closed their grip. Keep both
//! hands and the camera on the live handle until the spring has returned.
use super::{Handling, HandlingPose, Plan, VisitStep, charger, plan::ease};
use bevy::prelude::*;
use kilowatt_tycoon::{
    components::{Technician, TechnicianMovement, TechnicianPhase},
    helpers::SiteProjection,
    resources::{HeroAssignment, ServiceContact, TILE_SIZE, TechnicianState},
};

#[derive(Clone, Copy, Debug, PartialEq)]
pub(in crate::live) enum Helper {
    Operator,
    Technician(Entity),
}

#[derive(Clone, Copy, Debug)]
pub(in crate::live) struct Rescue {
    pub helper: Helper,
    pub stance: Transform,
    /// Seconds since the worker planted their feet.
    pub elapsed: f32,
    /// A release confirmed by the simulation, independent of animation time.
    pub released: Option<f32>,
}

impl Rescue {
    pub fn reach(self) -> f32 {
        ease(self.elapsed, 0.12, 0.94) * (1. - ease(self.released.unwrap_or(0.), 0.32, 0.90))
    }
    pub fn pressure(self) -> f32 {
        ease(self.elapsed, 0.97, 1.39) * (1. - ease(self.released.unwrap_or(0.), 0.15, 0.38))
    }
    pub fn engaged(self) -> bool {
        self.released.is_none() && self.pressure() >= 1.
    }
    pub fn grip(self, mut frame: HandlingPose) -> HandlingPose {
        let model = frame.action.model;
        // Seat the little finger forward of the elbow in the casting.
        // The worker holds this position longer than a normal insertion.
        let mut brace = charger::brace(model);
        brace.translation.z -= if model == 1 { 0.005 } else { 0.012 };
        frame.root = self.stance;
        frame.action = super::people::ServiceAction {
            model,
            // The nearer arm works the catch. Bracing with this arm would
            // hide the paddle behind the worker's elbow on left-side ports.
            left: frame.action.left,
            grip: Some(frame.plug.mul_transform(charger::grip(model))),
            support: Some(frame.plug.mul_transform(brace)),
            gaze: Some(
                frame
                    .plug
                    .transform_point(charger::release_pad(model, frame.latch)),
            ),
            reach: self.reach(),
            assist: ease(self.elapsed, 0.11, 0.78)
                * (1. - ease(self.released.unwrap_or(0.), 0.37, 0.87)),
            effort: self.effort(),
            ..default()
        };
        frame
    }
    pub fn withdrawing(self) -> bool {
        self.released.is_some_and(|t| t >= 0.93)
    }

    /// Allow one step of clearance after the grip opens, before the
    /// customer moves forward into the same patch of pavement.
    pub fn clear(self) -> bool {
        self.released.is_some_and(|t| t >= 1.20)
    }
    pub fn effort(self) -> f32 {
        let t = self.elapsed;
        let push = ease(t, 0.59, 1.23) * (1. - ease(t, 1.57, 1.94));
        let pull = ease(t, 1.59, 2.14) * (1. - ease(self.released.unwrap_or(0.), 0., 0.51));
        (0.76 * pull - 0.68 * push) * self.reach()
    }
}

impl Handling {
    /// Only show work done on the live job. Counting animation seconds
    /// would overstate progress while the worker is still reaching in.
    pub(in crate::live) fn release_progress(
        &self,
        driver: Entity,
        hero: &HeroAssignment,
        tech: &TechnicianState,
    ) -> Option<f32> {
        let frame = self.get(driver)?;
        let r = frame.rescue.filter(|r| r.engaged() && frame.caught)?;
        let v = self.visits.get(&driver)?;
        match r.helper {
            Helper::Operator if hero.releasing_connector() && hero.target()?.1 == v.charger => {
                Some(hero.progress())
            }
            Helper::Technician(_) if tech.active_charger() == Some(v.charger) => {
                let total = v.latch.tech_seconds?.max(0.001);
                Some((1. - tech.repair_remaining()? / total).clamp(0., 1.))
            }
            _ => None,
        }
    }
    /// Reserve the customer's waiting spot throughout the rescue, including
    /// the first step of the return. Keep the worker's route behind them.
    pub(in crate::live) fn waiting_drivers(&self) -> impl Iterator<Item = Vec2> + '_ {
        self.poses.iter().filter_map(|(id, frame)| {
            if frame.step != VisitStep::Stuck {
                return None;
            }
            let plan = &self.visits.get(id)?.plan;
            Some(plan.sample(plan.end, true).root.translation.xz())
        })
    }
    /// Dispatch continues to the same spot if the player changes view.
    pub(in crate::live) fn service_stance(&self, unit: Entity) -> Option<Transform> {
        let visit = self.visits.values().find(|v| v.charger == unit)?;
        visit.latch.waiting?;
        Some(visit.plan.service_stance())
    }

    pub(in crate::live) fn rescuer(
        &self,
        worker: Helper,
    ) -> Option<(Entity, Entity, &HandlingPose, Rescue)> {
        self.poses.iter().find_map(|(&driver, frame)| {
            let r = frame
                .rescue
                .filter(|r| r.helper == worker && !r.withdrawing())?;
            Some((self.visits.get(&driver)?.charger, driver, frame, r))
        })
    }
}

#[derive(bevy::ecs::system::SystemParam)]
pub(super) struct Crew<'w, 's> {
    pub hero: Res<'w, HeroAssignment>,
    patrol: Res<'w, crate::live::host::Patrol>,
    pub host: Query<'w, 's, &'static Transform, With<crate::live::host::Host>>,
    pub tech: Res<'w, TechnicianState>,
    workers: Query<
        'w,
        's,
        (
            Entity,
            &'static Technician,
            &'static TechnicianMovement,
            &'static GlobalTransform,
        ),
    >,
}

pub(super) enum Arrival {
    Near(f32),
    AtHandle(Helper),
}

impl Crew<'_, '_> {
    /// Dispatch has priority when both responders are assigned. The
    /// operator stays clear of a technician's arms in that case.
    pub(super) fn present(
        &self,
        scene: &super::Scene,
        charger: Entity,
        stance: Transform,
    ) -> Option<Arrival> {
        let distance = |p: Vec3| p.xz().distance(stance.translation.xz());
        // Film the last five metres at walking pace. Scale the camera's
        // virtual clock, so watching never makes the walk cost more.
        let near =
            |metres: f32, speed: f32| (metres < 5.).then(|| Arrival::Near((0.61 / speed).min(1.)));
        if self.tech.is_charger_queued(charger) {
            let (id, tech, movement, at) = self
                .workers
                .iter()
                .find(|(_, t, ..)| t.target_charger == charger)?;
            let d = distance(scene.map(at.translation().truncate()));
            return match tech.phase {
                TechnicianPhase::Working if d < 0.045 => {
                    Some(Arrival::AtHandle(Helper::Technician(id)))
                }
                TechnicianPhase::WalkingToCharger => {
                    near(d, movement.speed * SiteProjection::TILE_METERS / TILE_SIZE)
                }
                _ => None,
            };
        }
        let at = self.host.single().ok()?;
        let d = distance(at.translation);
        if self.patrol.walking_to(charger) {
            return near(d, crate::live::host::WALK_SPEED);
        }
        if !self.hero.guards(scene.site?, charger) {
            return None;
        }
        if d < 0.045 && at.rotation.angle_between(stance.rotation) < 0.078 {
            Some(Arrival::AtHandle(Helper::Operator))
        } else {
            near(d, crate::live::host::STEP_SPEED)
        }
    }
}

/// Cleared every frame. The rigs write back only after solving contact
/// with their own hand. A recalled hero cannot authorize a later job.
pub(in crate::live) fn reset_contact(
    scene: Res<super::Scene>,
    mut contact: ResMut<ServiceContact>,
) {
    *contact = ServiceContact {
        viewed: scene.site.filter(|_| scene.active),
        ..default()
    };
}

impl super::latch::Handoff {
    pub(super) fn attend(&mut self, stance: Transform, who: Option<Helper>, seconds: f32) {
        if self.released_at.is_some() || self.waiting.is_none() {
            return;
        }
        let Some(helper) = who.filter(|_| self.waiting.is_some_and(|w| w >= 1.36)) else {
            self.rescue = None;
            return;
        };
        let r = self.rescue.get_or_insert(Rescue {
            helper,
            stance,
            elapsed: 0.,
            released: None,
        });
        if r.helper != helper {
            r.helper = helper;
            r.elapsed = 0.;
        }
        r.stance = stance;
        r.elapsed += seconds;
    }

    pub(super) fn free(&mut self, seconds: f32) -> bool {
        let Some(r) = &mut self.rescue else {
            return true;
        };
        *r.released.get_or_insert(0.) += seconds;
        r.clear()
    }

    pub(super) fn handover(&self, frame: &mut HandlingPose) {
        debug_assert_eq!(frame.step, VisitStep::Stuck);
        let mut travel = if self.released_at.is_some() {
            Plan::FREE_PLAY
        } else {
            0.
        };
        if let Some(r) = self.rescue {
            frame.rescue = Some(r);
            frame.latch = frame.latch.max(r.pressure());
            // Ease pressure off the hook before squeezing. Under load
            // the gasket gives slightly, but the plug can only spring
            // free after the live repair has succeeded.
            let free = ease(r.released.unwrap_or(0.), 0., 0.16);
            travel = (r.effort() * 0.0025).lerp(Plan::FREE_PLAY, free);
            // Once help is here, follow the work instead of continuing to
            // wave over the rescuer's shoulder.
            if let Some(signal) = frame.action.signal.as_mut() {
                let watch = ease(r.elapsed, 0., 0.53);
                signal.wave *= 1. - watch;
                signal.target = signal.target.lerp(frame.plug.translation, watch);
            }
        }
        if travel != 0. {
            frame.plug.translation += frame.plug.rotation * Vec3::Z * travel;
            if frame.action.grip.is_some() {
                frame.action.grip =
                    Some(frame.plug.mul_transform(charger::grip(frame.action.model)));
                if frame.action.support.is_some() {
                    frame.action.support =
                        Some(frame.plug.mul_transform(charger::brace(frame.action.model)));
                }
            }
        }
    }
}
