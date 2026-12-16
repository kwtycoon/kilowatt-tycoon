//! Mechanical foley follows the same accepted movement as the glove.
//! No looping device sounds, and no extra sounds from cursor or retry events.
use super::Cue;
use bevy::prelude::Entity;
use kilowatt_tycoon::systems::garage::{Action, Status, Work};

#[derive(Default)]
pub(super) struct Latch(Option<(Entity, u32, f32)>);
impl Latch {
    pub(super) fn advance(&mut self, id: Entity, w: &Work, held: bool, mut emit: impl FnMut(Cue)) {
        if w.status != Status::Working {
            return;
        }
        let Some(action) = w.last.filter(|a| a.duration() > 0.) else {
            return;
        };
        let previous = self
            .0
            .filter(|(unit, n, _)| *unit == id && *n == w.ticket_step)
            .map_or(0., |(_, _, p)| p);
        let now = w.progress();
        self.0 = Some((id, w.ticket_step, now));
        if previous == 0. && now >= 1. {
            return;
        }
        if held && previous == 0. {
            emit(match action {
                Action::FitProud | Action::Slip => Cue::Withdraw,
                Action::Retainer => Cue::Click,
                _ => Cue::Seat,
            });
        } else if !held {
            clips(action, w.door, previous, now, &mut emit);
        }
    }
}

fn clips(action: Action, opening: bool, last: f32, p: f32, mut emit: impl FnMut(Cue)) {
    let mut hit = |at, cue| {
        if last < at && p >= at {
            emit(cue);
        }
    };
    use Action::*;
    use Cue::*;
    match action {
        Remove | Drawer(_) | Filter => {
            hit(0.24, Withdraw);
            hit(0.33, Reel);
            hit(0.75, Cue::Seat);
        }
        KnockFilter(_) => hit(0.26, FilterTap),
        CleanFilter => {
            hit(0.12, Bristles);
            hit(0.46, Bristles);
        }
        Fit | Refit | ReplaceModule(_) | ReplaceFilter => {
            hit(0.26, Cover);
            hit(0.56, Withdraw);
            hit(0.73, Cue::Seat);
        }
        Door | ContinueLive | Directory | RearDoor => {
            hit(
                if opening || action == Directory {
                    0.28
                } else {
                    0.73
                },
                Click,
            );
            hit(0.47, Cover);
        }
        Switch | ModuleSwitch(_) => hit(0.56, Contactors),
        Lock | Retainer => hit(0.55, Unlock),
        Tag | Guide => hit(0.55, Click),
        Barriers | Shield | BranchGuard => {
            hit(0.24, Cover);
            hit(0.74, Cue::Seat);
        }
        Check | Startup | LoadTest => {
            hit(0.25, Click);
            hit(0.66, Contactors);
        }
        _ => {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn intake_foley_follows_impact_and_brush_without_replaying_on_pause() {
        let mut out = vec![];
        for action in [Action::KnockFilter(2), Action::CleanFilter] {
            for (from, to) in [(0., 0.24), (0.24, 0.4), (0.4, 0.4), (0.4, 1.)] {
                clips(action, true, from, to, |cue| out.push(cue));
            }
        }
        assert_eq!(out, [Cue::FilterTap, Cue::Bristles, Cue::Bristles]);
    }

    #[test]
    fn three_physical_contacts_survive_slow_frames_and_pause() {
        for fps in [12, 30, 60, 120] {
            let mut out = vec![];
            for i in 0..fps {
                let from = i as f32 / fps as f32;
                let to = (i + 1) as f32 / fps as f32;
                for (a, b) in [(from, to), (to, to)] {
                    clips(Action::Remove, true, a, b, |cue| out.push(cue));
                }
            }
            assert_eq!(out, [Cue::Withdraw, Cue::Reel, Cue::Seat]);
        }
    }
}
