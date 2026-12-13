//! A repair can be left without completing or paying for a replacement.
//! Only the final, reversible site cleanup can run on the player's behalf.
use super::*;
use ButtonAction::*;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) enum PackMode {
    Repair,
    Guided,
    Leaving,
}

impl Session {
    pub(super) fn packing(&self) -> bool {
        self.pack != PackMode::Repair
    }

    pub(super) fn leaving(&self) -> bool {
        self.pack == PackMode::Leaving
    }

    pub(super) fn set_pack(&mut self, mode: PackMode) {
        self.pack = mode;
        self.paused = false;
        self.leave_prompt = false;
        self.note = None;
        self.wide = false;
        self.before_overview = None;
        self.frame();
    }

    /// Keep the confirmation on the same clock and in the same controller
    /// as manual work. The state of the actual job determines the next step.
    pub(super) fn advance_exit(&self) -> Option<ButtonAction> {
        let w = self.work();
        if self.travelling() || w.remaining > 0. {
            return None;
        }
        match w.exit_step() {
            Some(Action::Cancel) => Some(Exit),
            Some(a) => Some(Do(a)),
            None => Some(Pack), // stop if the site changed
        }
    }

    fn leave_action(&self) -> Option<ButtonAction> {
        match self.work().exit_step() {
            Some(Action::Cancel) => Some(Exit),
            Some(_) => Some(PackAndLeave),
            None if self.work().status == Status::Working && !self.packing() => Some(Pack),
            None => None,
        }
    }

    pub(super) fn pause_default(&self) -> ButtonAction {
        // Losing focus or pausing with P must never arm Enter to cancel a job.
        if self.leave_prompt {
            self.leave_action().unwrap_or(Resume)
        } else {
            Resume
        }
    }

    pub(super) fn exit_options(&self) -> Vec<ButtonAction> {
        if self.leaving() {
            return vec![Pack];
        }
        let mut options = Vec::new();
        if self.hold.is_some() {
            options.push(Hold);
        }
        if self.pause_default() == Resume {
            options.extend(self.leave_action());
        } else {
            options.push(Resume);
        }
        if self.packing() {
            options.push(Pack);
        }
        options
    }

    pub(super) fn exit_activity(&self) -> String {
        let w = self.work();
        let a = if let Some(dest) = w.walking {
            Some(Action::Go(dest))
        } else if w.remaining > 0. {
            w.last
        } else {
            w.exit_step()
        };
        match a {
            Some(Action::Go(Location::Panel)) => "Heading to the panel".into(),
            Some(Action::Go(Location::Bay)) => format!("Heading to bay {:02}", self.number),
            // Directory toggles as soon as its animation starts.
            Some(Action::Directory) if w.directory == (w.remaining > 0.) => {
                "Opening the panel".into()
            }
            Some(Action::Directory) => "Closing the panel".into(),
            Some(Action::Tag) => "Collecting the tag".into(),
            Some(Action::Lock) => "Removing the personal lock".into(),
            Some(Action::Switch) => "Restoring power".into(),
            Some(Action::Barriers) => "Clearing the barriers".into(),
            _ => "Returning to the station".into(),
        }
    }

    pub(super) fn exit_message(&self) -> String {
        let w = self.work();
        let name = self.name();
        if self.leaving() {
            return if self.paused {
                "Resume to finish leaving or stop packing to continue the repair.".into()
            } else {
                format!("{name} will return automatically. Stop packing to take over.")
            };
        }
        if w.status != Status::Working {
            return "Resume to respond to the warning before leaving.".into();
        }
        if self.briefing {
            return "Return to the station without starting this job.".into();
        }
        let mut text = match w.exit_step() {
            Some(Action::Cancel) => "You can leave now. The repair stays unfinished.".to_string(),
            Some(_) => {
                let power = match w.circuit {
                    Circuit::Main => "the main supply".into(),
                    Circuit::Row(r) => format!("row {}", r + 1),
                    c => format!("bay {:02}", self.breaker_number(c)),
                };
                let next = match (w.off, w.directory, w.barriers) {
                    (true, _, true) => format!("restore power to {power} and clear the barriers"),
                    (true, _, false) => format!("restore power to {power}"),
                    (_, true, true) => "close the panel and clear the barriers".into(),
                    (_, true, _) => "close the panel".into(),
                    _ => "clear the barriers".into(),
                };
                format!("{name} will {next}. The repair stays unfinished.")
            }
            None => {
                let next = controls::suggest(w, self.chosen, true);
                let label = self.label(Do(next));
                if w.door && w.powered() {
                    format!(
                        "Live cabinet. Handling parts risks a fatal incident. The next step to leave is “{label}”."
                    )
                } else if self.paused && !self.packing() {
                    format!(
                        "Start with “{label}”. Secure the original parts and close the cabinet before leaving."
                    )
                } else {
                    format!("Choose “{label}” to continue packing up. The repair stays unfinished.")
                }
            }
        };
        if self.hold.is_some() && self.paused {
            text.push_str(" Saving keeps your progress instead.");
        }
        if w.parts + w.fees > 0. {
            text.push_str(&format!(
                " The ${:.2} already spent won't be refunded.",
                w.parts + w.fees
            ));
        }
        text
    }
}
