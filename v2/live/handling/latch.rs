//! The strokes that cannot simply play backwards. A poor fit repeats only
//! the last part of insertion. A lock which refuses to open has no timeout.
use super::{ACTION_RATE, HandlingPose, Plan, PlugPhase, Visit, VisitStep, charger, plan::ease};
use bevy::prelude::*;

use kwt_engine::handling::{CONFIRM, Latch, RETRY, Stroke};
pub(super) const CALL: f32 = 1.38;

#[derive(Clone, Copy, Default)]
pub(super) struct Handoff {
    progress: Latch,
    pub waiting: Option<f32>,
    pub rescue: Option<super::Rescue>,
    pub approach_rate: Option<f32>,
    pub tech_seconds: Option<f32>,
    pub released_at: Option<f32>,
    pub greeted: bool,
    pub acknowledged: bool,
    pub thanked: bool,
}

impl Visit {
    /// Feed the rig's measured stroke, turn and rescue time into the shared
    /// controller. The rig never advances the plug phase independently.
    pub(super) fn handle(
        &mut self,
        phase: &mut PlugPhase,
        mut dt: f32,
        release: bool,
        jammed: bool,
    ) -> bool {
        let latch = &mut self.latch;
        let before = *phase;
        let mut blocked = jammed;
        match before {
            PlugPhase::Stuck => {
                self.plan.catch_latch(&mut self.cursor);
                let elapsed = dt * 1.8 / ACTION_RATE;
                if jammed {
                    *latch.waiting.get_or_insert(CALL) += elapsed;
                } else {
                    latch
                        .released_at
                        .get_or_insert(latch.waiting.unwrap_or(CALL));
                    if latch.free(dt / ACTION_RATE) {
                        let waiting = latch.waiting.get_or_insert(CALL);
                        *waiting = (waiting.min(CALL) - elapsed).max(0.);
                        if *waiting <= 0. {
                            latch.waiting = None;
                        }
                    } else {
                        blocked = true;
                    }
                    blocked |= latch.waiting.is_some();
                }
            }
            PlugPhase::Fitting if release => {
                if latch.progress.retry > 0. && latch.progress.retry < RETRY {
                    self.cursor = latch.retry_cursor(&self.plan);
                }
                self.interrupted = true;
                self.turn = self.plan.turn_back(self.cursor);
            }
            PlugPhase::Seated if jammed => self.plan.catch_latch(&mut self.cursor),
            PlugPhase::Returning => {
                if let Some(turn) = &mut self.turn {
                    dt = turn.advance(dt);
                    if dt <= 0. {
                        return false;
                    }
                    self.turn = None;
                }
            }
            _ => {}
        }
        let finished = latch.progress.advance(
            phase,
            &mut self.cursor,
            Stroke {
                seat: self.plan.seat,
                end: self.plan.end,
                hold_at: self.plan.hold_at(),
                retry_mark: self.plan.loose_fit().then(|| self.plan.retry_mark()),
            },
            dt,
            release,
            blocked,
        );
        if *phase == PlugPhase::Stuck && before != PlugPhase::Stuck {
            latch.waiting = Some(0.);
        }
        finished
    }
}

impl Handoff {
    // The failed insertion backs off until even the longest pin is clear.
    // Re-use the original keyed stroke for both moves, including the wrists.
    fn retry_cursor(&self, plan: &Plan) -> f32 {
        let retreat =
            ease(self.progress.retry, 0.12, 0.44) * (1. - ease(self.progress.retry, 0.62, RETRY));
        plan.retry_mark().lerp(plan.align + 0.36, retreat)
    }

    pub(super) fn pose(&self, plan: &Plan, cursor: f32) -> Option<HandlingPose> {
        if let Some(t) = self.waiting {
            // After two failed pulls the driver lets go, stands up and
            // steps aside. The charge flap, lead and vehicle stay connected.
            let mut frame = plan.sample(plan.seat + 1.32 * ease(t, 0., CALL), true);
            frame.step = VisitStep::Stuck;
            frame.caught = self.released_at.is_none();
            frame.action.wait = 0.;
            frame.latch = 1. - ease(t, 0., 0.22);
            let signal = ease(t, 0.75, 1.31);
            if signal > 0. {
                let desk = plan.base.transform_point(vec3(0., 1.45, 0.87));
                // If the lock opens mid-wave, lower that same raised arm
                // without snapping back to the idle pose or winding time back.
                let last = self.released_at.unwrap_or(t);
                let lowering = last.min(CALL) - t.min(CALL);
                let cycle = (last - 0.75).rem_euclid(7.8);
                let wave = ease(cycle, 0., 0.49)
                    * (1. - ease(cycle, 1.45, 2.1))
                    * (1. - ease(lowering, 0., 0.51));
                frame.action.signal = Some(super::people::Signal {
                    target: desk,
                    amount: signal,
                    wave,
                    beat: last + lowering,
                    urgent: true,
                    left: (frame.root.rotation.inverse() * (desk - frame.root.translation)).x >= 0.,
                });
            }
            self.handover(&mut frame);
            return Some(frame);
        }
        if self.progress.retry > 0. && self.progress.retry < RETRY {
            let mut frame = plan.sample(self.retry_cursor(plan), false);
            frame.step = VisitStep::Reseat;
            let pull = 0.65
                * ease(self.progress.retry, 0.08, 0.23)
                * (1. - ease(self.progress.retry, 0.23, 0.45));
            let brace =
                1. - ease(self.progress.retry, 0.01, 0.15) + ease(self.progress.retry, 0.64, 0.94);
            frame.action.effort = frame.action.effort * brace + pull;
            frame.latch = 1.
                - 0.74
                    * ease(self.progress.retry, 0.34, 0.48)
                    * (1. - ease(self.progress.retry, 0.55, 0.68));
            return Some(frame);
        }
        if self.progress.check > 0. && self.progress.check < CONFIRM {
            let mut frame = plan.sample(cursor, false);
            let test = ease(self.progress.check, 0.055, 0.21)
                * (1. - ease(self.progress.check, 0.23, 0.4));
            // A short check against the locked catch. Keep all terminals
            // inside their wells and let the support hand relax first.
            frame.plug.translation += frame.plug.rotation * Vec3::Z * (0.0012 * test);
            frame.action.grip = Some(frame.plug.mul_transform(charger::grip(plan.model)));
            if frame.action.support.is_some() {
                frame.action.support = Some(frame.plug.mul_transform(charger::brace(plan.model)));
                frame.action.assist = 1.
                    - 0.22
                        * ease(self.progress.check, 0.28, 0.44)
                        * (1. - ease(self.progress.check, 0.44, CONFIRM));
            }
            frame.action.effort = 0.37 * test;
            frame.step = VisitStep::Check;
            return Some(frame);
        }
        None
    }
}
