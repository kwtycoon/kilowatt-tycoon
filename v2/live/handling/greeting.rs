//! The operator looks at one customer at a time. Calls take priority over
//! a thank-you after a release and a passing greeting.
use super::{Handling, Visit, VisitStep, people::Signal, plan::ease};
use bevy::prelude::*;
use kilowatt_tycoon::resources::{HeroActivity, HeroAssignment};

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Cue {
    Hello,
    Thanks,
    Help,
}

#[derive(Clone, Copy)]
pub(super) struct Exchange {
    driver: Entity,
    cue: Cue,
    left: bool,
    elapsed: f32,
    free_hand: f32,
}

fn free_for(visit: &Visit, step: VisitStep) -> f32 {
    match step {
        VisitStep::Approach => visit.plan.lift - 0.51 - visit.cursor,
        VisitStep::BackToDoor => visit.cursor - visit.plan.exit,
        VisitStep::StepAway | VisitStep::Waiting => 1.54,
        _ => 0.,
    }
}

impl Handling {
    pub(in crate::live) fn acknowledgement(&self) -> Option<Signal> {
        let exchange = self.exchange?;
        let driver = self.get(exchange.driver)?;
        let t = exchange.elapsed;
        let amount = ease(t, 0., 0.24) * (1. - ease(t, 1.05, 1.48));
        Some(Signal {
            target: driver.root.translation + Vec3::Y * 1.55,
            beat: t,
            amount,
            wave: amount,
            urgent: exchange.cue == Cue::Help,
            left: exchange.left,
        })
    }

    pub(in crate::live) fn greeting(&self, driver: Entity) -> bool {
        self.exchange
            .is_some_and(|e| e.cue == Cue::Hello && e.driver == driver)
    }

    pub(in crate::live) fn thanking(&self, driver: Entity) -> bool {
        self.exchange
            .is_some_and(|e| e.cue == Cue::Thanks && e.driver == driver)
    }

    pub(super) fn acknowledge(&mut self, hero: &HeroAssignment, position: Option<Vec3>, dt: f32) {
        let Some(position) = position else {
            self.exchange = None;
            return;
        };
        self.quiet = (self.quiet - dt).max(0.);
        if let Some(cue) = &mut self.exchange {
            cue.elapsed += dt;
            // Overview compresses the walk, while a stationary customer
            // still has time for a full gesture. Fit the nod to the stride.
            if cue.free_hand > 0.
                && let Some(frame) = self.poses.get(&cue.driver)
            {
                let left = free_for(&self.visits[&cue.driver], frame.step);
                cue.elapsed = cue.elapsed.max(1.49 * (1. - left / cue.free_hand));
            }
            if cue.elapsed > 1.48 || !self.poses.contains_key(&cue.driver) {
                self.exchange = None;
            }
        }
        let free = matches!(hero.activity, HeroActivity::Idle | HeroActivity::Guarding);
        let offered = self
            .poses
            .iter()
            .filter_map(|(&id, frame)| {
                let visit = self.visits.get(&id)?;
                let d = frame.root.translation.xz().distance_squared(position.xz());
                let assigned = hero.target().is_some_and(|(_, e)| e == visit.charger);
                let cue = if frame.step == VisitStep::Stuck {
                    if visit.latch.acknowledged
                        || visit.latch.released_at.is_some()
                        || frame.action.signal.is_none()
                        || (!assigned && (!free || d > 5.2 * 5.2))
                    {
                        return None;
                    }
                    Cue::Help
                } else if !free
                    || self.exchange.is_some()
                    || d > 4.6 * 4.6
                    || frame.action.reach > 0.
                    || free_for(visit, frame.step) < 0.72
                {
                    return None;
                } else if frame.step == VisitStep::BackToDoor
                    && assigned
                    && visit.latch.released_at.is_some()
                    && !visit.latch.thanked
                {
                    Cue::Thanks
                } else if !visit.latch.greeted && self.quiet <= 0. {
                    Cue::Hello
                } else {
                    return None;
                };
                Some((id, cue, assigned, d))
            })
            .min_by(|a, b| {
                b.1.cmp(&a.1)
                    .then(b.2.cmp(&a.2))
                    .then(a.3.total_cmp(&b.3))
                    .then(a.0.cmp(&b.0))
            });

        if let Some((id, cue, _, _)) = offered
            && dt > 0.
        {
            let visit = self.visits.get_mut(&id).unwrap();
            visit.latch.acknowledged |= cue == Cue::Help;
            visit.latch.thanked |= cue == Cue::Thanks;
            visit.latch.greeted = true;
            let root = self.poses[&id].root;
            let local = root.rotation.inverse() * (position - root.translation);
            self.exchange = Some(Exchange {
                driver: id,
                cue,
                left: local.x >= 0.,
                elapsed: 0.,
                free_hand: free_for(visit, self.poses[&id].step),
            });
            self.quiet = 3.6;
        }
        let Some(cue) = self.exchange else { return };
        let frame = self.poses.get_mut(&cue.driver).unwrap();
        let target = position + Vec3::Y * 1.53;
        if cue.cue == Cue::Help {
            if let Some(signal) = &mut frame.action.signal {
                signal.target = target;
            }
            return;
        }
        // Finish a wave before reaching the holster or the vehicle door.
        // A customer already waiting for power pockets their phone first.
        let available = free_for(&self.visits[&cue.driver], frame.step);
        if frame.board.is_some() || frame.action.reach > 0. || available <= 0. {
            return;
        }
        let beat = cue.elapsed;
        let weight =
            ease(beat, 0.02, 0.32) * (1. - ease(beat, 1.01, 1.43)) * ease(available, 0., 0.42);
        frame.action.wait *= 1. - weight;
        frame.action.signal = Some(Signal {
            target,
            amount: weight,
            wave: if cue.cue == Cue::Thanks {
                0. // A nod on the walk back, after the lead is secure.
            } else {
                ease(beat, 0.18, 0.47) * (1. - ease(beat, 0.86, 1.22))
            },
            beat,
            urgent: false,
            left: cue.left,
        });
    }
}
