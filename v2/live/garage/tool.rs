//! Precision work. The player's hands drive a reversible pose up to the
//! point of contact. Only a committed contact reaches the service desk.
use super::*;
use Action::{Fit, FitProud, Retainer, Seat, Slip};
use ButtonAction::{Apply, Do, PutDown, Shift};
use kilowatt_tycoon::ui::input::Interaction;

const FIT: f32 = 0.18;
const MAX_ENTRY: f32 = 0.52;
const TORQUE: std::ops::RangeInclusive<f32> = 0.58..=0.84;

#[derive(Clone, Copy, PartialEq)]
pub(in crate::live) enum Click {
    PickUp,
    Detent,
    Ratchet,
    Stop,
}

#[derive(Clone, Copy)]
pub(super) struct Tool {
    pub action: Action,
    age: f32,
    value: f32,
    goal: f32,
    anchor: Option<(f32, f32)>,
    turning: bool,
    held: f32,
    since: f32,
    direction: i8,
    bump: f32,
    returning: bool,
}

#[derive(Clone, Copy)]
pub(super) struct Release {
    progress: f32,
    value: f32,
}

impl Tool {
    fn new(action: Action, lean: f32) -> Self {
        let value = if action == Retainer { 0. } else { lean };
        Self {
            action,
            value,
            goal: value,
            age: 0.,
            anchor: None,
            turning: false,
            held: 0.,
            since: 0.,
            direction: 0,
            bump: 0.,
            returning: false,
        }
    }
    pub(super) fn align(self) -> bool {
        self.action != Retainer
    }
    pub(super) fn band(self) -> (f32, f32) {
        if self.align() {
            ((1. - FIT) * 0.5, (1. + FIT) * 0.5)
        } else {
            (*TORQUE.start(), *TORQUE.end())
        }
    }
    pub(super) fn progress(self) -> f32 {
        if self.align() {
            (self.value + 1.) * 0.5
        } else {
            self.value
        }
    }
    pub(super) fn ready(self) -> bool {
        if self.align() {
            self.value.abs() <= FIT
        } else {
            TORQUE.contains(&self.value)
        }
    }
    fn reach(self) -> f32 {
        if self.action == Fit { 1.24 } else { 0.28 }
    }
    fn pose(self) -> f32 {
        let end = match self.action {
            Fit => 0.78,
            Seat => 0.32,
            _ => 0.24 + 0.37 * self.value,
        };
        end * (self.age / self.reach()).min(1.)
    }
    pub(super) fn feedback(self) -> &'static str {
        if self.returning {
            return "Putting down";
        }
        if self.bump > 0. {
            return "Rail blocked · realign";
        }
        if self.age < self.reach() {
            return if self.align() {
                "Taking hold"
            } else {
                "Engaging tool"
            };
        }
        if self.align() {
            if self.ready() {
                "Aligned · press home"
            } else if self.value > 0. {
                "Move left"
            } else {
                "Move right"
            }
        } else if self.ready() {
            "Release now"
        } else if self.value > *TORQUE.end() {
            "Overtightened"
        } else if self.turning {
            "Keep turning"
        } else if self.value > 0. {
            "Loose · keep turning"
        } else {
            "Ready"
        }
    }
    fn result(self) -> Option<Action> {
        if self.align() {
            if self.ready() {
                Some(self.action)
            } else if self.action == Fit && self.value.abs() <= MAX_ENTRY {
                Some(FitProud)
            } else {
                None
            }
        } else if self.ready() {
            Some(Retainer)
        } else if self.value > *TORQUE.end() {
            Some(Slip)
        } else {
            None
        }
    }

    fn shift(&mut self, dir: i8, dt: f32) {
        if self.direction != dir {
            self.since = 0.;
            self.direction = dir;
        }
        if dir != 0 {
            let step = if self.since == 0. {
                0.135
            } else if self.since > 0.245 {
                dt * 1.18
            } else {
                0.
            };
            self.goal = (self.goal + dir as f32 * step).clamp(-1., 1.);
            self.since += dt;
        }
        self.value += (self.goal - self.value) * (1. - (-24. * dt).exp());
    }
    fn crank(&mut self, down: bool, dt: f32) -> Option<Action> {
        if down {
            if !self.turning {
                self.held = 0.;
            }
            self.turning = true;
            self.held += dt;
            self.value = (self.value + dt * 0.61).min(1.);
            if self.value >= 1. {
                return Some(Slip);
            }
        } else if self.turning {
            self.turning = false;
            // Short presses are individual ratchet strokes, also useful for
            // players who cannot sustain a hold on a phone.
            self.value = (self.value + (0.13 - self.held * 0.61).max(0.)).min(1.);
            return self.result();
        }
        None
    }
}

impl Session {
    pub(super) fn release_pointer(&mut self) {
        self.drag = None;
        if let Some(t) = &mut self.tool {
            t.turning = false;
            t.anchor = None;
            t.direction = 0;
        } else {
            self.preview = None;
        }
    }
    pub(super) fn begin_precision(&mut self, a: Action) -> bool {
        let w = self.work();
        if self.tool.is_some()
            || self.paused
            || self.packing()
            || self.wide
            || self.briefing
            || !w.door
            || !w.shield_out
            || w.remaining > 0.
            || w.status != Status::Working
        {
            return false;
        }
        let slot = w.slots[w.head];
        let valid = match a {
            Fit => slot.assembly == Assembly::Empty && slot.free,
            Seat => slot.proud && slot.free && slot.loose,
            Retainer => slot.assembly != Assembly::Empty && slot.loose,
            _ => false,
        };
        if !valid {
            return false;
        }
        let mut pose = w.clone();
        let lean = if (self.number + w.head + w.revision[w.head] as usize).is_multiple_of(2) {
            0.65
        } else {
            -0.65
        };
        let mut tool = Tool::new(a, lean);
        if let Some(p) = self.preview.as_ref().filter(|p| p.last == Some(a)) {
            tool.age = p.progress() * tool.reach() / 0.78;
        }
        let slot = &mut pose.slots[pose.head];
        if a == Fit {
            slot.assembly = Assembly::Replacement;
        }
        if a == Retainer {
            slot.loose = false;
        }
        pose.last = Some(a);
        pose.remaining = a.duration() * (1. - tool.pose());
        self.frame();
        self.tool = Some(tool);
        self.preview = Some(pose);
        self.release = None;
        self.note = None;
        self.feedback = Some(Click::PickUp);
        true
    }
    pub(super) fn finish_precision(&mut self, a: Action) {
        self.release = None;
        if let Some(tool) = self.tool.take() {
            let p = tool.pose();
            self.release = Some(Release {
                progress: p,
                value: tool.value,
            });
            self.order.work.remaining = self.order.work.remaining.min(a.duration() * (1. - p));
            self.preview = None;
        }
    }
    pub(super) fn precision_pose(&self, pose: &mut cabinet::Pose) {
        let w = self.work();
        let i = w.head;
        // A missed insertion stays a few millimetres proud. The guide
        // compresses it partway but leaves the amber telltales visible.
        for k in 0..w.count {
            pose.short_seat[k] *= 0.04 + 0.12 * pose.guide[k];
        }
        if let Some(t) = self.tool {
            if t.align() {
                let bump = (t.bump * std::f32::consts::PI / 0.38).sin().max(0.);
                pose.alignment[i] = t.value;
                pose.short_seat[i] = 1. - 0.19 * bump;
            } else {
                pose.torque[i] = t.value;
            }
        } else if let Some(drop) = self.release
            && w.remaining > 0.
        {
            let u =
                ((w.progress() - drop.progress) / (1. - drop.progress).max(0.001)).clamp(0., 1.);
            let relax = (1. - 1.85 * u).max(0.).powi(2);
            if matches!(w.last, Some(Fit | FitProud | Seat)) {
                pose.alignment[i] = drop.value * relax;
                pose.short_seat[i] = if w.slots[i].proud {
                    0.16 + 0.84 * relax
                } else {
                    relax
                };
            } else {
                pose.torque[i] = drop.value * (1. - u);
                if w.last == Some(Slip) {
                    pose.retainers[i] = 1. - 0.80 * relax;
                }
            }
        }
    }
    pub(in crate::live) fn service_click(&self) -> Option<Click> {
        self.feedback
    }
    pub(in crate::live) fn placed_by_hand(&self) -> bool {
        self.release.is_some()
    }

    pub(super) fn manipulate(
        &mut self,
        input: &Input,
        clicked: Option<ButtonAction>,
        esc: bool,
    ) -> Option<ButtonAction> {
        let mut t = self.tool.take()?;
        let dt = input.clock.delta_secs().clamp(0., 0.15);
        let prior = t;
        if esc || clicked == Some(PutDown) {
            t.returning = true;
        }
        if t.returning {
            t.age -= dt * 1.75;
            if t.age <= 0. {
                self.preview = None;
                self.feedback = Some(Click::Stop);
                return None;
            }
        } else {
            t.age = (t.age + dt).min(t.reach());
            t.bump = (t.bump - dt).max(0.);
        }
        let keys = &input.keys;
        let held = |a| {
            input
                .held
                .iter()
                .any(|(i, b)| *b == a && *i == Interaction::Pressed)
        };
        let cursor = input.pointer.screen_position;
        let on_part = cursor.is_some_and(|p| overlay::in_scene(input, p, self));
        if !t.returning
            && on_part
            && input.pointer.just_pressed
            && let Some(p) = cursor
        {
            t.anchor = Some((p.x, t.value));
        }
        let mut done = None;
        if !t.returning && t.align() {
            let left = keys.any_pressed([KeyCode::ArrowLeft, KeyCode::KeyA]) || held(Shift(-1));
            let right = keys.any_pressed([KeyCode::ArrowRight, KeyCode::KeyD]) || held(Shift(1));
            if let (Some((x, start)), Some(p)) = (t.anchor, cursor) {
                let span = (input.window.width() * 0.29).clamp(88., 208.);
                t.goal = (start + (p.x - x) / span).clamp(-1., 1.);
            }
            t.shift(i8::from(right) - i8::from(left), dt);
            if t.ready() && !prior.ready() {
                self.feedback = Some(Click::Detent);
            }
            if t.age >= t.reach()
                && (clicked == Some(Apply)
                    || keys.any_just_pressed([KeyCode::Enter, KeyCode::Space]))
            {
                done = t.result();
                if done.is_none() {
                    t.bump = 0.38;
                    self.feedback = Some(Click::Stop);
                }
            }
        } else if !t.returning && t.age >= t.reach() {
            let down = held(Apply)
                || keys.any_pressed([KeyCode::Enter, KeyCode::Space])
                || t.anchor.is_some() && input.pointer.pressed;
            done = t.crank(down, dt);
            if t.ready() && !prior.ready() {
                self.feedback = Some(Click::Detent);
            } else if (t.value * 9.) as u8 != (prior.value * 9.) as u8 {
                self.feedback = Some(Click::Ratchet);
            }
        }
        if !input.pointer.pressed || input.pointer.just_released {
            t.anchor = None;
        }
        if let Some(p) = &mut self.preview {
            p.remaining = t.action.duration() * (1. - t.pose());
            p.elapsed = self.order.work.elapsed;
        }
        self.tool = Some(t);
        done.map(Do)
    }
}

// Play the same hold, nudge and release gestures as a keyboard player.
// Test callers never write to the work order or to the tool itself.
#[cfg(not(target_arch = "wasm32"))]
impl Session {
    pub(in crate::live) fn tool_input(&self, keys: &mut ButtonInput<KeyCode>) -> bool {
        for key in [KeyCode::ArrowLeft, KeyCode::ArrowRight, KeyCode::Space] {
            keys.release(key);
        }
        let Some(t) = self.tool else {
            return false;
        };
        if t.age < t.reach() {
            return true;
        }
        if t.align() {
            if t.goal.abs() > 0.11 {
                keys.press(if t.goal > 0. {
                    KeyCode::ArrowLeft
                } else {
                    KeyCode::ArrowRight
                });
            } else if t.ready() {
                keys.press(KeyCode::Enter);
            }
        } else if t.value < 0.665 {
            keys.press(KeyCode::Space);
        }
        true
    }
    pub(in crate::live) fn working_part(&self) -> Option<(Action, f32, bool)> {
        self.tool.map(|t| (t.action, t.value, t.age >= t.reach()))
    }
    pub(in crate::live) fn scrubbing(&self) -> bool {
        self.preview.is_some() && self.tool.is_none()
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn alignment_allows_visible_near_misses_but_stops_a_sideways_insert() {
        assert_eq!(Tool::new(Fit, -0.65).result(), None);
        assert_eq!(Tool::new(Fit, 0.39).result(), Some(FitProud));
        assert_eq!(Tool::new(Seat, 0.39).result(), None);
        assert_eq!(Tool::new(Seat, -0.1).result(), Some(Seat));
        assert_eq!(Tool::new(Fit, 0.).result(), Some(Fit));
    }
    #[test]
    fn full_strokes_and_short_taps_work_at_different_frame_rates() {
        for fps in [12, 24, 30, 60, 144] {
            let dt = 1. / fps as f32;
            let mut t = Tool::new(Retainer, 0.);
            for _ in 0..fps {
                assert_eq!(t.crank(true, dt), None);
            }
            assert_eq!(t.crank(false, dt), Some(Retainer));
            let mut t = Tool::new(Retainer, 0.);
            for _ in 0..4 {
                assert_eq!(t.crank(true, dt), None);
                assert_eq!(t.crank(false, dt), None);
            }
            assert_eq!(t.crank(true, dt), None);
            assert_eq!(t.crank(false, dt), Some(Retainer));
            let mut t = Tool::new(Retainer, 0.);
            assert_eq!((0..(2 * fps)).find_map(|_| t.crank(true, dt)), Some(Slip));
        }
    }
}
