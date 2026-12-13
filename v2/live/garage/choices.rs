//! Manual mode gives every available action the same visual weight.
//! Keep an action's position independent of the recommended solution.
use super::*;
use Action::*;
use ButtonAction::*;

impl Session {
    pub(super) fn can_guide(&self) -> bool {
        !self.paused
            && !self.packing()
            && !self.work().complete()
            && self.work().status == Status::Working
            && self.tool.is_none()
            && self.occupancy == BayStatus::Free
    }

    pub(super) fn deciding(&self) -> bool {
        self.can_guide()
            && !self.briefing
            && !self.placing()
            && !self.empty_at_bay()
            && !self.guided
            && !self.wide
            && (self.detail.is_none()
                || self.rack_open()
                || self.cooling_open()
                || self.detail == Some(cabinet::Part::Rear))
    }

    pub(super) fn actions(&self) -> (Option<ButtonAction>, Vec<ButtonAction>) {
        let primary = self.primary();
        let mut options = self.options();
        if !self.deciding() {
            return (primary, options);
        }
        options.extend(primary);
        // In manual play choose from the full directory without suggesting
        // the answer or displacing the remaining keyboard shortcuts.
        options.retain(|a| !matches!(a, Do(SelectCircuit(c)) if *c != Circuit::Main));
        if !self.rack_open() {
            options.retain(|a| !matches!(a, Do(Drawer(_))));
        }
        options.sort_by_key(|a| match *a {
            Do(Suspend) => 0,
            Do(Door) => 1,
            Do(Barriers) => 2,
            Do(Directory) => 3,
            Do(SelectCircuit(_)) => 4,
            Do(Switch) => 7,
            Do(Lock) => 8,
            Do(Tag) => 9,
            Do(Check) => 10,
            Do(Shield | RearDoor | BranchGuard) => 11,
            Inspect(cabinet::Part::Rack) => 12,
            Inspect(cabinet::Part::Fan) | Do(KnockFilter(_)) => 13,
            Do(CleanFilter) => 14,
            Do(Filter) => 15,
            Do(ReplaceFilter) => 16,
            Do(Drawer(i)) => 13 + i,
            Do(ModuleSwitch(_)) => 16,
            Do(ReplaceModule(_)) => 17,
            Do(Guide) => 18,
            Do(Retainer) => 19,
            Do(Select(_)) => 20,
            Do(Remove | Refit) => 21,
            Do(Fit | Seat) => 22,
            Do(Upgrade) => 23,
            Do(Action::Startup) => 24,
            Do(LoadTest) => 25,
            Do(HandBack) => 26,
            Do(Go(_)) => 27,
            _ => 28,
        });
        (None, options)
    }

    pub(super) fn filter_key(&self, a: ButtonAction) -> Option<usize> {
        if !self.work().power.filter_out {
            return None;
        }
        match a {
            Do(KnockFilter(_)) => Some(1),
            Do(CleanFilter) => Some(2),
            Do(Filter) => Some(3),
            Do(ReplaceFilter) => Some(4),
            _ => None,
        }
    }

    /// Tapping until the last speck falls out removes both free actions.
    /// Never move the purchase into a key formerly used for cleaning.
    pub(super) fn numbered_actions(&self) -> Vec<(ButtonAction, usize)> {
        let (primary, options) = self.actions();
        let mut list = Vec::with_capacity(options.len() + 1);
        if let Some(a) = primary {
            list.push((a, 0));
        }
        for (i, a) in options.into_iter().enumerate() {
            list.push((a, self.filter_key(a).unwrap_or(i + 1)));
        }
        if self.work().power.filter_out {
            list.sort_by_key(|&(a, _)| self.filter_key(a).unwrap_or(5));
        }
        list
    }

    pub(super) fn suggested_spot(&self) -> Option<ButtonAction> {
        if self.deciding() {
            None
        } else {
            self.primary()
        }
    }

    pub(super) fn rear_view(&self) -> bool {
        self.work().power.rear_open
            || matches!(
                self.detail,
                Some(cabinet::Part::Rear | cabinet::Part::Inlet | cabinet::Part::Output)
            )
    }

    pub(super) fn at_test_bay(&self) -> bool {
        let w = self.work();
        w.recheck
            || w.measuring().is_some()
            || (w.location == Location::Bay
                && w.tag
                && !w.door
                && !w.serviced()
                && !w.verified
                && w.status == Status::Working
                && !w.recovery)
    }

    pub(super) fn behind(&self) -> bool {
        self.rear_view() || self.work().last == Some(RearDoor) && self.work().remaining > 0.
    }

    pub(super) fn cooling_open(&self) -> bool {
        self.work().power.filter_out || self.detail == Some(cabinet::Part::Fan)
    }

    pub(super) fn rack_open(&self) -> bool {
        self.work().power.drawer.is_some() || self.detail == Some(cabinet::Part::Rack)
    }

    pub(super) fn rack_actions(&self) -> Vec<ButtonAction> {
        let job = self.work().power;
        let main = self.primary();
        let mut list = Vec::new();
        if let Some(i) = job.drawer {
            list.push(Do(Drawer(i)));
            list.push(Do(ModuleSwitch(i)));
            if !job.purchased[i] {
                list.push(Do(ReplaceModule(i)));
            }
        } else {
            list.extend((0..job.spec.count).map(|i| Do(Drawer(i))));
            list.push(Return);
        }
        list.retain(|a| main != Some(*a));
        list
    }

    /// Observations, not a walkthrough. Failed measurements, prices and
    /// warnings always stay visible, even with all suggestions switched off.
    pub(super) fn evidence(&self) -> String {
        let w = self.work();
        if let Test::Failed(reason) = w.test {
            return reason.into();
        }
        if let Some(i) = w.power.drawer {
            let m = w.power.rack.modules[i];
            return format!(
                "P{}   ·   Rev {:02}   ·   {}% wear   ·   {}% heat",
                i + 1,
                m.revision + 1,
                (100. * m.wear).round() as u32,
                (100. * m.heat).round() as u32
            );
        }
        if self.rack_open() {
            return "Each drawer feeds the same output. Standby and tripped modules supply 0 kW."
                .into();
        }
        if w.location == Location::Panel {
            if !w.directory {
                if w.verified && !w.serviced() {
                    return format!("Panel closed. Bay {:02} remains isolated.", self.number);
                }
                if w.serviced() && !w.off {
                    return format!("Supply restored. Startup is at bay {:02}.", self.number);
                }
                return format!("Panel closed   ·   Work order for bay {:02}", self.number);
            }
            if !w.off {
                return if self.chosen {
                    self.selection_message()
                } else {
                    format!("Job for bay {:02}. Select a breaker.", self.number)
                };
            }
            let route = self.circuit_name(w.circuit);
            let state = if w.verified {
                "Verified"
            } else if w.tag {
                "Tagged"
            } else if w.lock {
                "Locked"
            } else if w.off {
                "Supply off"
            } else {
                "Supply on"
            };
            if w.lock && w.tag && !w.verified {
                return format!(
                    "{route} tagged. Test isolation at charger {:02}.",
                    self.number
                );
            }
            return if w.feeds_ticket() {
                format!("{route}   ·   {state}")
            } else {
                format!(
                    "{route}   ·   {state}. Bay {:02} is still live.",
                    self.number
                )
            };
        }
        if w.verified && !w.door && !w.serviced() && w.last == Some(Check) {
            return w.facts.into();
        }
        if w.tag && !w.verified && !w.door {
            if w.last == Some(Check) {
                return w.facts.into();
            }
            return format!("Bay {:02}   ·   Test inside the rear hatch.", self.number);
        }
        if w.tested() {
            return w.test_summary();
        }
        let target = HEAD[w.quote.target];
        let which = HEAD[w.head];
        if w.door && w.shield_out {
            let slot = w.slots[w.head];
            if let Some(Do(Select(i))) = self.primary() {
                let other = w.slots[i];
                let issue = if other.assembly == Assembly::Empty {
                    "has an empty slot"
                } else if other.proud {
                    "is showing an amber stripe"
                } else if other.loose && other.free {
                    "has a loose guide and retainer"
                } else if other.loose {
                    "has a loose retainer"
                } else if other.free {
                    "is out of its guide"
                } else {
                    "is the cable on the ticket"
                };
                return format!("Cable {which} is secure. Cable {} {issue}.", HEAD[i]);
            }
            if slot.proud {
                return format!("Cable {which} is not flush. The amber stripe is still visible.");
            }
            if slot.assembly == Assembly::Empty {
                return if w.head != w.quote.target && w.quote.fault.is_some() && !w.serviced() {
                    format!(
                        "Slot {which} is empty. Its original is on the bottom shelf. The damaged cable is {target}."
                    )
                } else {
                    format!("Slot {which} is empty. Take {which} from the top shelf of the cart.")
                };
            }
            if w.head != w.quote.target
                && slot.assembly == Assembly::Original
                && (slot.free || slot.loose)
            {
                return format!(
                    "Cable {which} is the spare. Secure it before returning to {target}."
                );
            }
            return match (slot.assembly, slot.free, slot.loose) {
                (Assembly::Original, false, false) => format!(
                    "Two parts hold cable {which}. The guide clips the cable and the retainer locks the cassette."
                ),
                (Assembly::Original, true, true) => {
                    format!("Cable {which} is free. The cassette slides out as one piece.")
                }
                (Assembly::Original, false, true) => {
                    format!("The guide still holds cable {which}.")
                }
                (Assembly::Original, true, false) => {
                    format!("The retainer still locks cable {which} in place.")
                }
                (_, false, false) => {
                    format!("New cable {which} secured. The cover is on the cart.")
                }
                (_, true, true) => {
                    format!("New cable {which} fitted. The cable guide and retainer are loose.")
                }
                (_, false, true) => format!("Cable {which} clipped in. The retainer is loose."),
                (_, true, false) => {
                    format!("Retainer locked. The guide on cable {which} is loose.")
                }
            };
        }
        if w.door {
            return if w.power.task == ServiceTask::Filter && w.serviced() {
                format!(
                    "Filter seated at {:.0}% airflow. Close the service door to finish.",
                    w.power.rack.airflow() * 100.
                )
            } else if w.power.task == ServiceTask::Filter {
                "The air filter slides out just below the cooling fans.".into()
            } else if w.power.task == ServiceTask::Power && w.serviced() {
                format!(
                    "Rack checked at {:.1} kW. The cabinet door is still open.",
                    w.power.available_kw()
                )
            } else if w.serviced() {
                format!("Cable {target} fitted. The cabinet door is still open.")
            } else if w.power.task == ServiceTask::Power {
                "The power drawers are behind the fan bank.".into()
            } else if w.quote.fault.is_some() {
                format!(
                    "Cable {target} still needs replacing. Its cassette is under the lower cover."
                )
            } else if w.power.spec.count == 0 {
                format!("Cable {target} is under the lower cover.")
            } else {
                format!("Cable {target} is under the lower cover. Power drawers sit above it.")
            };
        }
        if w.serviced() {
            return if w.off {
                "Cabinet latched. The power panel still has this bay isolated.".into()
            } else {
                "Cabinet latched. Startup is available on the front display.".into()
            };
        }
        if w.power.task == ServiceTask::Filter {
            return format!(
                "Air filter   ·   {:.0}% airflow",
                100. * w.power.rack.airflow()
            );
        }
        if w.power.task == ServiceTask::Power {
            return "Work order   ·   Check converter output".into();
        }
        let subject = if self.cut { "Cut" } else { "Service" };
        format!(
            "Cable {target}   ·   {subject}   ·   Bay {:02}",
            self.number
        )
    }
}
