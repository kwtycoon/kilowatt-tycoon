//! The visible part, labelled button and keyboard perform the same action.
//! Suggestions never advance work automatically.
use super::*;
use Action::*;
use ButtonAction::*;
use Location::*;
use kilowatt_tycoon::ui::input::Interaction;

// One reversible action per gesture, even when the operator needs to
// put the original assemblies back with no money left for the new kit.
pub(super) fn suggest(w: &Work, chosen: bool, packing: bool) -> Action {
    if w.recheck {
        return Check;
    }
    if let Some(step) = w.recovery_step() {
        return step;
    }
    if packing && let Some(step) = w.exit_step() {
        return step;
    }
    let slot = w.slots[w.head];
    let new = w.serviced();
    let fail = matches!(w.test, Test::Failed(_));
    let restored = |s: &Slot| s.assembly == Assembly::Original && !s.free && !s.loose;
    let handback = if packing {
        w.slots.iter().all(restored)
    } else {
        new && !fail
            && w.slots
                .iter()
                .all(|slot| slot.assembly != Assembly::Empty && !slot.proud)
    };
    let remove = if packing {
        slot.assembly == Assembly::Replacement
    } else {
        slot.assembly == Assembly::Original
            && w.head == w.quote.target
            && w.power.task == ServiceTask::Cable
    };
    if w.location == Panel {
        let done = if handback {
            !w.off
        } else {
            w.lock && w.tag && !w.powered() && !w.local_trip
        };
        if done {
            if w.directory { Directory } else { Go(Bay) }
        } else if !w.directory {
            Directory
        } else if !w.off {
            if !chosen || !w.feeds_ticket() {
                SelectCircuit(Circuit::Bay)
            } else {
                Switch
            }
        } else if handback || w.powered() || w.local_trip {
            if w.tag {
                Tag
            } else if w.lock {
                Lock
            } else {
                Switch
            }
        } else if !w.lock {
            Lock
        } else if !w.tag {
            Tag
        } else {
            Go(Bay)
        }
    } else if w.door {
        if w.power.guard_up {
            BranchGuard
        } else if w.power.rear_open {
            RearDoor
        } else if w.power.filter_out {
            if !packing && let Some(i) = w.power.rack.filter.dirtiest() {
                // Demonstrate one tap. The next hint can clear all remaining
                // loose dust, even after crossing below the warning threshold.
                if w.power.filter_cleaned {
                    CleanFilter
                } else {
                    KnockFilter(i)
                }
            } else {
                Filter
            }
        } else if let Some(i) = w.power.drawer {
            let module = w.power.rack.modules[i];
            if !packing && !module.online() && (!module.tripped || module.heat <= 0.8) {
                ModuleSwitch(i)
            } else {
                Drawer(i)
            }
        } else if w.shield_out {
            if slot.assembly == Assembly::Empty {
                if !slot.free {
                    Guide
                } else if packing || w.head != w.quote.target {
                    Refit
                } else {
                    Fit
                }
            } else if remove {
                if !slot.free {
                    Guide
                } else if !slot.loose {
                    Retainer
                } else {
                    Remove
                }
            } else if slot.proud {
                if !slot.free {
                    Guide
                } else if !slot.loose {
                    Retainer
                } else {
                    Seat
                }
            } else if slot.free {
                Guide
            } else if slot.loose {
                Retainer
            } else if let Some(i) = (0..w.count).find(|&i| {
                if packing {
                    !restored(&w.slots[i])
                } else {
                    w.slots[i].proud
                        || w.slots[i].free
                        || w.slots[i].loose
                        || w.slots[i].assembly == Assembly::Empty
                }
            }) {
                Select(i)
            } else if !packing && !new && w.power.task == ServiceTask::Cable {
                Select(w.quote.target)
            } else {
                Shield
            }
        } else if !packing && w.power.task == ServiceTask::Filter && !new {
            Filter
        } else if !packing
            && (w.power.task != ServiceTask::Filter || w.power.available_kw() <= 0.)
            && let Some(i) = w.power.next_drawer()
        {
            Drawer(i)
        } else if !packing
            && !w.power.filter_cleaned
            && w.power.rack.filter_due()
            && (!w.power.filter_checked || w.power.rack.filter.dirtiest().is_some())
        {
            Filter
        } else if !packing && w.power.task == ServiceTask::Power && !new {
            Drawer(0)
        } else if handback && w.slots.iter().all(|s| !s.free) {
            Door
        } else {
            Shield
        }
    } else if packing && handback {
        if w.off { Go(Panel) } else { Barriers }
    } else if !packing && w.tested() {
        if w.off {
            Go(Panel)
        } else if w.test == Test::Startup {
            LoadTest
        } else if w.barriers {
            Barriers
        } else {
            HandBack
        }
    } else if handback {
        if w.off { Go(Panel) } else { Action::Startup }
    } else if !w.suspended {
        Suspend
    } else if !w.barriers {
        Barriers
    } else if !w.verified {
        if w.lock && w.tag && w.off && (w.feeds_ticket() || w.last != Some(Check)) {
            Check
        } else {
            Go(Panel)
        }
    } else {
        Door
    }
}

impl Session {
    pub(super) fn can_hire(&self) -> bool {
        self.estimate.is_some()
            && (self.occupancy == BayStatus::Free || self.can_defer || self.reservation.is_some())
    }

    pub(in crate::live) fn primary(&self) -> Option<ButtonAction> {
        let w = self.work();
        if self.fatal() {
            return Some(if self.retry { Retry } else { Menu });
        }
        if w.complete() {
            return Some(Exit);
        }
        if self.paused {
            return Some(self.pause_default());
        }
        if self.cable_brief() && self.quote_page != QuotePage::Service {
            return Some(BackToQuote);
        }
        if self.briefing {
            return (self.occupancy == BayStatus::Free).then_some(Hero);
        }
        if self.leaving() || self.travelling() || w.remaining > 0. {
            return None;
        }
        if self.placing() {
            return Some(if self.short_cable() {
                Restock
            } else {
                BringCart
            });
        }
        if w.recheck {
            return Some(Do(Check));
        }
        if let Some(step) = w.recovery_step() {
            return Some(Do(step));
        }
        if w.status == Status::Warning || self.incident() {
            return Some(Do(Back));
        }
        if self.tool.is_some() {
            return Some(Apply);
        }
        if self.wide {
            return Some(Return);
        }
        // Leave the main/row available to operate deliberately. When another
        // customer would lose service, the guided shortcut selects only the
        // ticketed breaker and requires a separate gesture to throw it.
        if self.guided
            && w.location == Panel
            && w.directory
            && !w.off
            && self.chosen
            && w.circuit != Circuit::Bay
            && self.readings.at_risk > 0
            && !self.packing()
            && !w.serviced()
        {
            return Some(Do(SelectCircuit(Circuit::Bay)));
        }
        if self.detail == Some(cabinet::Part::Rear) {
            return Some(Do(RearDoor));
        }
        if self.cooling_open() {
            return Some(Do(if w.power.filter_out {
                suggest(w, self.chosen, self.packing())
            } else {
                Filter
            }));
        }
        if w.power.drawer.is_some() {
            return Some(Do(suggest(w, self.chosen, self.packing())));
        }
        if self.detail == Some(cabinet::Part::Rack)
            && !w.shield_out
            && let a @ Drawer(_) = suggest(w, self.chosen, self.packing())
        {
            return Some(Do(a));
        }
        if self.detail.is_some() {
            return Some(Return);
        }
        if self.packing()
            && let Some(next) = w.exit_step()
        {
            return Some(if next == Cancel { Exit } else { PackAndLeave });
        }
        if self.short_cable() && !self.packing() && w.location == Bay {
            if self.can_restock() {
                return Some(Restock);
            }
            if w.door && !w.power.rear_open && !w.power.filter_out && w.power.drawer.is_none() {
                if !w.shield_out {
                    return Some(Do(Door));
                }
                let slot = w.slots[w.head];
                return Some(Do(if slot.assembly == Assembly::Empty {
                    if slot.free { Refit } else { Guide }
                } else if slot.free {
                    Guide
                } else if slot.loose {
                    Retainer
                } else if let Some(i) = (0..w.count).find(|&i| {
                    let slot = w.slots[i];
                    slot.assembly == Assembly::Empty || slot.free || slot.loose
                }) {
                    Select(i)
                } else {
                    Shield
                }));
            }
        }
        Some(Do(suggest(w, self.chosen, self.packing())))
    }

    pub(super) fn options(&self) -> Vec<ButtonAction> {
        let w = self.work();
        let mut list = vec![];
        if self.fatal() {
            if self.retry {
                list.push(Menu);
            }
            return list;
        }
        if w.complete() || self.incident() {
            return list;
        }
        if self.paused {
            return self.exit_options();
        }
        if self.leaving() || w.recheck || w.recovery || self.empty_at_bay() {
            return list;
        }
        if self.cable_brief() && self.quote_page != QuotePage::Service {
            return list;
        }
        if self.briefing {
            if self.occupancy != BayStatus::Free && self.can_defer {
                list.push(AfterVisit);
            }
            if self.can_hire() {
                list.push(Hire);
            }
            if let BayStatus::Occupied(visitor, _) = self.occupancy {
                list.push(SendAway(visitor));
            }
            list.push(Exit);
            return list;
        }
        if self.placing() {
            return if self.short_cable() {
                vec![BringCart]
            } else if self.can_restock() {
                vec![Restock]
            } else {
                vec![]
            };
        }
        if self.tool.is_some() {
            return vec![PutDown];
        }
        if self.travelling() || w.remaining > 0. {
            return list;
        }
        if w.status == Status::Warning {
            return vec![Do(ContinueLive)];
        }
        if self.packing() && !self.wide && self.detail.is_none() {
            return vec![Pack];
        }
        if self.rear_view() && !self.wide {
            if self.detail == Some(cabinet::Part::Rear) {
                return vec![Return];
            }
            if self.detail.is_some() {
                return list;
            }
            if w.power.guard_up {
                return (0..w.power.spec.count)
                    .map(|i| Do(ModuleSwitch(i)))
                    .collect();
            }
            return vec![
                Do(BranchGuard),
                Inspect(cabinet::Part::Inlet),
                Inspect(cabinet::Part::Output),
            ];
        }
        if self.cooling_open() && !self.wide {
            if !w.power.filter_out {
                list.push(Return);
            } else {
                let f = w.power.rack.filter;
                if let Some(i) = f.dirtiest() {
                    list.extend([Do(KnockFilter(i)), Do(CleanFilter)]);
                }
                if !w.power.filter_replaced && f.loading() > 0. {
                    list.push(Do(ReplaceFilter));
                }
                list.push(Do(Filter));
                let primary = self.primary();
                list.retain(|a| Some(*a) != primary);
            }
            return list;
        }
        if self.rack_open() && !w.shield_out && !self.wide {
            return self.rack_actions();
        }
        if self.detail.is_some() || self.wide {
            return list;
        }
        let slot = w.slots[w.head];
        let main = self.primary();
        let mut push = |a| {
            if main != Some(Do(a)) && !list.contains(&Do(a)) {
                list.push(Do(a));
            }
        };
        if w.location == Panel {
            if w.directory {
                if !w.off {
                    // The physical board and its compact keypad show every
                    // installed branch. Leave the main action list for work.
                    if !self.chosen || w.circuit != Circuit::Main {
                        push(SelectCircuit(Circuit::Main));
                    }
                    if self.chosen {
                        push(Switch);
                    }
                } else if w.tag {
                    push(Tag);
                } else if w.lock {
                    push(Lock);
                    push(Tag);
                } else {
                    push(Switch);
                    push(Lock);
                }
            }
            push(Directory);
            push(Go(Bay));
        } else if !w.door {
            if w.tested() && !w.off {
                if w.barriers {
                    push(Barriers);
                } else {
                    push(HandBack);
                }
            } else {
                if !w.suspended {
                    push(Suspend);
                }
                if !w.barriers && !w.tested() {
                    push(Barriers);
                }
                if (w.slots.iter().any(|s| s.purchased) || w.serviced())
                    && w.powered()
                    && w.test == Test::Pending
                {
                    push(Action::Startup);
                }
                if w.tag && !w.serviced() {
                    push(Check);
                }
                // Once the repaired bay is ready to start, there is no
                // breaker to restore. Keep panel access for rework or a trip.
                if main != Some(Do(Action::Startup)) {
                    push(Go(Panel));
                }
                push(Door);
                if w.barriers && !w.off {
                    push(Barriers);
                }
            }
        } else if !w.shield_out {
            push(Door);
            push(Shield);
            if w.power.spec.count > 0 && (self.deciding() || !matches!(main, Some(Do(Drawer(_))))) {
                list.push(Inspect(cabinet::Part::Rack));
            }
            if w.power.spec.count > 0 && !matches!(main, Some(Do(Filter))) {
                list.push(Inspect(cabinet::Part::Fan));
            }
            list.push(Inspect(cabinet::Part::Controller));
            if w.power.spec.count > 0 {
                list.push(Inspect(cabinet::Part::Rear));
            }
        } else {
            if slot.assembly == Assembly::Empty {
                push(Refit);
                push(Fit);
            } else {
                if w.count == 2 {
                    push(Select(1 - w.head));
                }
                push(Retainer);
                push(Guide);
                if slot.free && slot.loose {
                    push(Remove);
                }
                if !slot.loose {
                    push(Shield);
                }
            }
            if !slot.purchased && !w.guides[w.head] {
                push(Upgrade);
            }
        }
        if self.can_restock() && main != Some(Restock) {
            list.push(Restock);
        }
        list
    }

    pub(super) fn label(&self, action: ButtonAction) -> String {
        self.label_for(action, self.work())
    }
    pub(super) fn label_for(&self, action: ButtonAction, w: &Work) -> String {
        let lead = HEAD[w.head];
        if let Do(a) = action
            && let Some(part) = self.missing(w, a)
        {
            return format!("{} bin empty", part.name());
        }
        match action {
            BringCart => return format!("Bring cart to bay {:02}", self.number),
            Restock => "Restock at locker",
            Hero => return format!("Repair as {}", host::call_sign(self.worker)),
            Hire if self.occupancy != BayStatus::Free => "Book technician",
            Hire if self.tech_available => "Call technician",
            Hire => "Queue technician",
            AfterVisit => "Service after visit",
            SendAway(_) => return format!("Send driver away    {} rep", BayStatus::REPUTATION),
            PartsAndCosts => "Parts & costs",
            CustomizeCable => "Customize cable",
            BackToQuote if self.quote_page == QuotePage::Customize => "Back to parts",
            BackToQuote => "Back to quote",
            Guidance if self.guided => "Hide hints",
            Guidance => "Show hints",
            Leave => "Leave repair",
            Pause => "Pause",
            Apply if self.tool.is_some_and(|t| t.align()) => "Press into place",
            Apply => "Hold to tighten",
            Shift(-1) => "Move left",
            Shift(_) => "Move right",
            PutDown => "Put down",
            Resume if self.leaving() => "Resume packing",
            Resume if self.packing() => "Continue packing",
            Resume => "Resume job",
            Pack if self.leaving() => "Stop packing",
            Pack if self.packing() => "Keep repairing",
            Pack => "Guide me out",
            PackAndLeave => "Pack up & leave",
            Hold => self.hold.unwrap_or("Save job"),
            Overview => "Lot view",
            BreakerView if self.breaker_close => "Full panel",
            BreakerView => "Close-up",
            Return if self.rack_open() => "Back to the cabinet",
            Return => "Back to the job",
            Retry => "Retry from morning",
            Menu if self.practice => "Retry practice",
            Menu => "Company menu",
            Exit if self.briefing && self.reservation.is_some() => "Back to station · Keep hold",
            Exit if self.briefing => "Back to station",
            Exit if self.paused || self.packing() => "Leave unfinished",
            Exit => "Return to station",
            Inspect(cabinet::Part::Rack) => "Inspect power rack",
            Inspect(cabinet::Part::Fan) => "Inspect cooling",
            Inspect(cabinet::Part::Controller) => "Inspect controller",
            Inspect(cabinet::Part::Rear) => "Rear power bay",
            Inspect(cabinet::Part::Inlet) => "Inspect supply",
            Inspect(cabinet::Part::Output) => match self.model {
                4 => "Pump and outputs",
                5 => "Media and output",
                _ => "Inspect outputs",
            },
            Inspect(_) => "Inspect",
            Do(a) => match a {
                Plan(ServiceTask::Cable) => "Cable",
                Plan(ServiceTask::Power) => "Power rack",
                Plan(ServiceTask::Filter) => "Air filter",
                RearDoor if w.power.rear_open => "Close rear door",
                RearDoor => "Open rear door",
                BranchGuard if w.power.guard_up => "Lower module guard",
                BranchGuard => "Lift module guard",
                Filter if w.power.filter_out => "Stow filter",
                Filter => "Pull filter",
                KnockFilter(_) => "Knock dust off",
                CleanFilter => "Sweep filter",
                ReplaceFilter => {
                    return format!("New filter   ·   ${:.0}", w.power.spec.filter_price());
                }
                Drawer(i) if w.power.drawer == Some(i) => return format!("Stow module P{}", i + 1),
                Drawer(i) => {
                    return format!(
                        "Pull P{}    ·    {}",
                        i + 1,
                        w.power.rack.modules[i].condition()
                    );
                }
                ModuleSwitch(i) if w.power.guard_up => {
                    return format!("P{}   ·   {}", i + 1, w.power.switching(i));
                }
                ModuleSwitch(i) => w.power.switching(i),
                ReplaceModule(i) => {
                    return format!("New P{}    ·    ${:.0}", i + 1, w.power.spec.module_price());
                }
                Suspend => "Stop bookings",
                Barriers if w.barriers => "Clear barriers",
                Barriers => "Place barriers",
                Go(Bay) => return format!("Go to bay {:02}", self.number),
                Go(Panel) if w.off && (w.serviced() || self.packing()) => {
                    "Go to panel   ·   Restore"
                }
                Go(Panel) => "Go to panel",
                Directory if w.directory => "Close panel door",
                Directory => "Open panel door",
                SelectCircuit(Circuit::Main) => "Main   ·   All bays",
                SelectCircuit(Circuit::Row(r)) => return format!("Select row {}", r + 1),
                SelectCircuit(c) => return format!("Select bay {:02}", self.breaker_number(c)),
                Switch => {
                    return match (w.off, w.circuit) {
                        (true, Circuit::Main) => "Restore main power".into(),
                        (false, Circuit::Main) => "Switch off all bays".into(),
                        (true, Circuit::Row(r)) => format!("Restore row {}", r + 1),
                        (false, Circuit::Row(r)) => format!("Switch off row {}", r + 1),
                        (true, c) => format!("Restore bay {:02}", self.breaker_number(c)),
                        (false, c) => format!("Switch off bay {:02}", self.breaker_number(c)),
                    };
                }
                Lock if w.lock => "Remove personal lock",
                Lock => "Fit personal lock",
                Tag if w.tag => "Collect tag",
                Tag => "Sign and attach tag",
                Secure => "Secure work area",
                Check if w.recheck => "Recheck voltage",
                Check if w.verified => "Test again",
                Check => "Test for voltage",
                Door if w.door => "Latch cabinet door",
                Door if !w.verified => "Open without test",
                Door => "Open service door",
                ContinueLive => "Accept fatal risk",
                Back if w.status == Status::Warning => "Back to safety",
                Back => "Acknowledge incident",
                Shield if w.shield_out => "Refit cover",
                Shield
                    if w.power.task == ServiceTask::Cable && !w.serviced() && !self.packing() =>
                {
                    return format!("Lift cover   ·   Cable {}", HEAD[w.quote.target]);
                }
                Shield => "Lift off cover",
                Seat => "Reseat cassette",
                Slip => "Tool slipped",
                FitProud => "Check the fit",
                Retainer if w.slots[w.head].loose => "Tighten retainer",
                Retainer => "Release retainer",
                Guide if w.slots[w.head].free => "Clip cable into guide",
                Guide => "Unclip cable guide",
                Remove => return format!("Slide out {lead}"),
                Fit => return format!("Fit new {lead}   ·   \u{24}{:.0}", w.next_price()),
                Refit if w.head == w.quote.target && !self.packing() && !self.short_cable() => {
                    return format!("Refit old {lead}   ·   Pack up");
                }
                Refit => return format!("Refit original {lead}"),
                Upgrade if w.stock[w.head] => "Use factory guide",
                Upgrade => "Swivel guide   +$85",
                Action::Startup => "Run startup test",
                LoadTest => "Run load test",
                HandBack => "Reopen bay",
                Cancel => "Leave job",
                Select(i) if i == w.quote.target && w.quote.fault.is_some() && !w.serviced() => {
                    return format!("Select damaged cable {}", HEAD[i]);
                }
                Select(i) => return format!("Select cable {}", HEAD[i]),
                Finish(i) => ["Factory", "Teal", "Orange"][i as usize],
            },
        }
        .to_string()
    }

    pub(super) fn spot(&self, action: ButtonAction) -> Option<Point> {
        use cabinet::Part as C;
        use panel::Part as P;
        let w = self.work();
        let i = w.head;
        match action {
            Return if self.wide => Some(if w.location == Bay {
                Point::Cabinet
            } else {
                Point::Panel
            }),
            BringCart => Some(Point::Cabinet),
            Do(SelectCircuit(c)) => Some(Point::Directory(P::Switch(self.breaker_index(c)))),
            Do(Switch) => Some(Point::Directory(P::Switch(self.breaker_index(w.circuit)))),
            Do(Directory) => Some(Point::Directory(P::Door)),
            Do(Lock) => Some(Point::Directory(P::Lock)),
            Do(Tag) => Some(Point::Directory(P::Tag)),
            Do(Check) => Some(Point::Equipment(
                if w.power.rear_open || w.measuring().is_some_and(|meter| meter.kit_out()) {
                    C::Isolation
                } else {
                    C::Rear
                },
            )),
            Do(Go(Bay)) => Some(Point::Cabinet),
            Do(Suspend) => Some(Point::Equipment(C::Display)),
            Do(Action::Startup | LoadTest) => Some(Point::Equipment(C::Reader)),
            Do(Go(Panel)) => Some(Point::Panel),
            Do(Barriers) => Some(Point::Barricade),
            Do(Door | ContinueLive) => Some(Point::Equipment(C::Door)),
            Do(Shield) => Some(Point::Equipment(C::Shield)),
            Do(RearDoor) => Some(Point::Equipment(C::Rear)),
            Do(BranchGuard) => Some(Point::Equipment(C::Guard)),
            Do(Filter) => Some(Point::Equipment(C::Filter)),
            Do(KnockFilter(i)) => Some(Point::Equipment(C::Pleats(i))),
            Do(CleanFilter | ReplaceFilter) => Some(Point::Equipment(C::FilterMedia)),
            Do(Drawer(i)) => Some(Point::Equipment(C::Module(i))),
            Do(ReplaceModule(i)) => Some(Point::Equipment(C::ModuleCore(i))),
            Do(ModuleSwitch(i)) if w.power.guard_up => Some(Point::Equipment(C::Branch(i))),
            Do(ModuleSwitch(i)) => Some(Point::Equipment(C::ModuleControl(i))),
            Do(Retainer | Slip) => Some(Point::Equipment(C::Retainer(i))),
            Do(Guide) => Some(Point::Equipment(C::Guide(i))),
            Do(Remove | Seat) => Some(Point::Equipment(C::Cassette(i))),
            Do(Select(j)) => Some(Point::Equipment(C::Cassette(j))),
            Do(Fit | FitProud)
                if !self.work().tech
                    && !w.slots[i].purchased
                    && !self
                        .delivery
                        .stock
                        .has(kilowatt_tycoon::resources::Spare::Cable) =>
            {
                None
            }
            Do(Fit | FitProud) => Some(Point::Equipment(C::Spare(i))),
            Do(Refit) => Some(Point::Equipment(C::Old(i))),
            // The reverse face is occluded from the front.
            Inspect(C::Rear) => None,
            Inspect(p) => Some(Point::Equipment(p)),
            _ => None,
        }
    }
}

// A preview changes only the pose. Pull back to the starting point or
// release off the work surface to cancel. An exposed, unverified part
// cannot be moved by previewing it.
fn pull(w: &Work, action: Action, length: f32) -> Option<Work> {
    if length < 7. || w.status != Status::Working || w.remaining > 0. {
        return None;
    }
    let mut pose = w.clone();
    let slot = &mut pose.slots[w.head];
    match action {
        Directory if w.location == Panel => pose.directory = !w.directory,
        // Reuse every mechanical interlock, including the thermal reset
        // limit. This copy has no connection to the charger or ledger.
        RearDoor | BranchGuard | Filter | CleanFilter | Drawer(_) | ModuleSwitch(_)
            if w.verified && !w.powered() =>
        {
            pose.act(action, 0., || 1.).ok()?;
        }
        Door | Shield if w.power.rear_open => return None,
        Door if (w.verified || w.door)
            && !w.shield_out
            && !w.power.filter_out
            && w.power.drawer.is_none() =>
        {
            pose.door = !w.door
        }
        Shield
            if w.verified
                && !w.power.filter_out
                && w.power.drawer.is_none()
                && (!w.shield_out
                    || w.slots
                        .iter()
                        .all(|s| !s.loose && s.assembly != Assembly::Empty)) =>
        {
            pose.shield_out = !w.shield_out
        }
        Remove if w.verified && slot.loose && slot.free && slot.assembly != Assembly::Empty => {
            slot.assembly = Assembly::Empty
        }
        Fit | Refit if w.verified && slot.free && slot.assembly == Assembly::Empty => {
            slot.assembly = if action == Fit {
                Assembly::Replacement
            } else {
                Assembly::Original
            }
        }
        _ => return None,
    }
    let limit = match action {
        Remove | Fit | Refit => 0.46,
        CleanFilter => 0.92,
        ModuleSwitch(_) => 0.50,
        _ => 0.69,
    };
    let progress = ((length - 7.) / 146.).clamp(0., 1.) * limit;
    pose.remaining = action.duration() * (1. - progress);
    pose.last = Some(action);
    Some(pose)
}

// Sliding the chosen switch is reversible until release. Scale the
// detent to the projected arc, with enough dead travel for phone taps.
fn switch_pull(delta: Vec2, stroke: Vec2, scale: f32) -> f32 {
    let direction = stroke.normalize_or_zero();
    let along = direction.dot(delta);
    if along <= 0. || delta.perp_dot(direction).abs() > along {
        return 0.;
    }
    let dead = 6. * scale;
    let stop = (stroke.length() * 0.65).max(22. * scale);
    ((along - dead) / (stop - dead)).clamp(0., 1.)
}

impl Drag {
    pub(super) fn brush_hint(self, scale: f32, canvas: Rect) -> Option<&'static str> {
        let target = self.target?;
        if !self.dragged || !matches!(target.action, Do(KnockFilter(_))) {
            return None;
        }
        let amount = switch_pull(self.position - self.origin, target.stroke?, scale);
        Some(if !canvas.contains(self.position) || amount == 0. {
            "Release to cancel"
        } else if amount < 1. {
            "Keep swiping right"
        } else {
            "Release to clean"
        })
    }
}

fn switch_preview(w: &Work, amount: f32) -> Option<Work> {
    if amount <= 0.
        || w.lock
        || w.tag
        || !w.directory
        || w.location != Panel
        || w.remaining > 0.
        || w.status != Status::Working
        || w.local_trip
    {
        return None;
    }
    let mut p = w.clone();
    p.off = !w.off;
    p.last = Some(Switch);
    p.remaining = Switch.duration() * (1. - (0.23 + amount * 0.27));
    Some(p)
}

// On a slow WebGL frame a press, motion and release can all arrive
// together. Pick the part at the start of that stroke, then measure
// the pull to its last position. A pinch or a cancelled touch never fits
// a part, even if a mouse cursor was previously over the work area.
#[derive(Default)]
struct ScenePointer {
    start: Option<Vec2>,
    position: Option<Vec2>,
    pressed: bool,
    released: bool,
}

fn scene_pointer(pointer: &GamePointer, touches: &Touches) -> ScenePointer {
    let mut contacts = touches.iter().chain(touches.iter_just_released());
    if touches.any_just_canceled() {
        return ScenePointer::default();
    }
    if let Some(touch) = contacts.next() {
        if contacts.next().is_some() {
            return ScenePointer::default();
        }
        let id = touch.id();
        let released = touches.just_released(id);
        return ScenePointer {
            start: touches.just_pressed(id).then(|| touch.start_position()),
            position: Some(touch.position()),
            pressed: !released,
            released,
        };
    }
    ScenePointer {
        start: pointer.screen_position.filter(|_| pointer.just_pressed),
        position: pointer.screen_position,
        pressed: pointer.pressed,
        released: pointer.just_released,
    }
}

// A submenu owns its shortcuts. A stale press, T or a numbered shortcut
// from the quote must never dispatch someone while browsing parts.
fn browse(
    page: QuotePage,
    w: &Work,
    keys: &ButtonInput<KeyCode>,
    clicked: Option<ButtonAction>,
) -> Option<ButtonAction> {
    if keys.just_pressed(KeyCode::Enter) {
        return Some(BackToQuote);
    }
    if keys.just_pressed(KeyCode::KeyP) {
        return Some(Pause);
    }
    let next = match page {
        QuotePage::Parts if keys.just_pressed(KeyCode::KeyC) => Some(CustomizeCable),
        QuotePage::Parts if keys.just_pressed(KeyCode::KeyA) => Some(Do(Select(0))),
        QuotePage::Parts if keys.just_pressed(KeyCode::KeyB) => Some(Do(Select(1))),
        QuotePage::Customize if keys.just_pressed(KeyCode::KeyC) => {
            Some(Do(Finish((w.finish + 1) % 3)))
        }
        QuotePage::Customize if keys.just_pressed(KeyCode::KeyU) => Some(Do(Upgrade)),
        _ => clicked,
    }?;
    match (page, next) {
        (_, BackToQuote | Pause | Guidance)
        | (QuotePage::Parts, CustomizeCable)
        | (QuotePage::Customize, Do(Finish(_))) => Some(next),
        (QuotePage::Parts, Do(Select(i))) if i < w.count => Some(next),
        (QuotePage::Customize, Do(Upgrade)) if !w.guides[w.head] => Some(next),
        _ => None,
    }
}

pub(super) fn read(s: &mut Session, input: &mut Input) -> Option<ButtonAction> {
    let keys = &mut input.keys;
    let esc = keys.just_pressed(KeyCode::Escape);
    keys.clear_just_pressed(KeyCode::Escape);
    let clicked = input
        .buttons
        .iter()
        .find_map(|(i, a)| (*i == Interaction::Pressed).then_some(*a));
    let w = s.work();
    if w.complete() {
        if s.fatal() {
            return clicked.or_else(|| {
                keys.just_pressed(KeyCode::Enter)
                    .then(|| s.primary())
                    .flatten()
            });
        }
        return clicked.or_else(|| (esc || keys.just_pressed(KeyCode::Enter)).then_some(Exit));
    }
    if w.status == Status::Warning && !s.paused {
        return clicked.or_else(|| {
            if esc || keys.just_pressed(KeyCode::Enter) {
                Some(Do(Back))
            } else {
                keys.just_pressed(KeyCode::KeyY).then_some(Do(ContinueLive))
            }
        });
    }
    if clicked == Some(Leave) && !s.paused && !s.briefing {
        return Some(Leave);
    }
    if s.leaving() && !s.paused {
        if esc || keys.just_pressed(KeyCode::KeyP) || clicked == Some(Pause) {
            return Some(Pause);
        }
        // Repeating the confirmation key must not cancel the walk.
        if clicked == Some(Pack) {
            return Some(Pack);
        }
        return s.advance_exit();
    }
    if s.tool.is_some() && !s.paused {
        if keys.just_pressed(KeyCode::KeyP) || clicked == Some(Pause) {
            return Some(Pause);
        }
        return s.manipulate(input, clicked, esc);
    }
    if s.cable_brief() && s.quote_page != QuotePage::Service {
        return if esc {
            Some(BackToQuote)
        } else {
            browse(s.quote_page, w, keys, clicked)
        };
    }
    if esc || keys.just_pressed(KeyCode::KeyP) {
        return Some(if s.paused {
            Resume
        } else if s.briefing && esc {
            Exit
        } else if esc && (s.wide || s.detail.is_some() || s.breaker_close) {
            Return
        } else if esc && !s.incident() {
            Leave
        } else {
            Pause
        });
    }
    if w.remaining > 0. && !s.paused {
        return clicked.filter(|a| *a == Pause);
    }
    if keys.just_pressed(KeyCode::KeyG) && s.can_guide() {
        keys.clear_just_pressed(KeyCode::KeyG);
        return Some(Guidance);
    }
    if s.briefing
        && matches!(
            clicked,
            Some(Do(Finish(_) | Upgrade | Select(_)) | CustomizeCable | BackToQuote)
        )
    {
        return None;
    }
    if let Some(action) = clicked {
        return Some(action);
    }
    if s.cable_brief() && keys.just_pressed(KeyCode::KeyC) {
        return Some(PartsAndCosts);
    }
    // T is always the paid order. A driver clearing the bay on the same
    // frame as 1 (free hold) must never turn that key into a purchase.
    if s.briefing && !s.paused && s.can_hire() && keys.just_pressed(KeyCode::KeyT) {
        keys.clear_just_pressed(KeyCode::KeyT);
        return Some(Hire);
    }
    if s.briefing && !s.paused && s.occupancy != BayStatus::Free {
        if s.can_defer && keys.just_pressed(KeyCode::Digit1) {
            return Some(AfterVisit);
        }
        return match s.occupancy {
            BayStatus::Occupied(visitor, _) if keys.just_pressed(KeyCode::KeyY) => {
                Some(SendAway(visitor))
            }
            _ => None,
        };
    }
    if keys.just_pressed(KeyCode::Enter) {
        return if s.deciding() {
            Some(Guidance)
        } else {
            s.primary()
        };
    }
    for (i, key) in [
        KeyCode::Digit1,
        KeyCode::Digit2,
        KeyCode::Digit3,
        KeyCode::Digit4,
        KeyCode::Digit5,
        KeyCode::Digit6,
        KeyCode::Digit7,
    ]
    .into_iter()
    .enumerate()
    {
        if keys.just_pressed(key) {
            return s.numbered_actions().into_iter().find_map(|(a, number)| {
                // Enter is also available for the highlighted action.
                // A hint never steals one of the four tray keys.
                (a != Hire && s.filter_key(a).unwrap_or(number) == i + 1).then_some(a)
            });
        }
    }
    if s.paused || s.incident() || s.travelling() {
        return None;
    }
    if keys.just_pressed(KeyCode::KeyR) && s.can_restock() {
        return Some(Restock);
    }
    if s.placing() {
        let pointer = scene_pointer(&input.pointer, &input.touches);
        if let Some(start) = pointer.start {
            let target = s
                .targets
                .iter()
                .copied()
                .filter(|t| {
                    (t.pos - start)
                        .abs()
                        .cmple(vec2(62., 54.) * input.scale.0)
                        .all()
                })
                .min_by(|a, b| {
                    a.pos
                        .distance_squared(start)
                        .total_cmp(&b.pos.distance_squared(start))
                });
            s.drag = target.map(|t| Drag {
                origin: start,
                position: start,
                dragged: false,
                target: Some(t),
            });
        }
        if let Some(drag) = &mut s.drag {
            if let Some(p) = pointer.position {
                drag.position = p;
                drag.dragged |= drag.origin.distance(p) > 8. * input.scale.0;
            }
            if pointer.released || !pointer.pressed {
                let drag = s.drag.take().unwrap();
                let at_bay = s.targets.iter().any(|t| {
                    t.point == Point::Cabinet
                        && (t.pos - drag.position)
                            .abs()
                            .cmple(vec2(65., 58.) * input.scale.0)
                            .all()
                });
                if pointer.released
                    && pointer.position.is_some()
                    && at_bay
                    && drag.target.is_some_and(|t| {
                        if drag.dragged {
                            t.point == Point::Cart
                        } else {
                            t.point == Point::Cabinet
                        }
                    })
                {
                    return Some(BringCart);
                }
            }
        }
        return None;
    }
    if keys.just_pressed(KeyCode::KeyZ) && s.can_inspect_breaker() {
        keys.clear_just_pressed(KeyCode::KeyZ);
        return Some(BreakerView);
    }
    if keys.just_pressed(KeyCode::KeyV) {
        return Some(if s.wide { Return } else { Overview });
    }
    if keys.just_pressed(KeyCode::KeyF) {
        return Some(Return);
    }
    if s.briefing {
        return None;
    }
    if keys.just_pressed(KeyCode::KeyA) {
        return Some(Do(Select(0)));
    }
    if keys.just_pressed(KeyCode::KeyB) && w.count == 2 {
        return Some(Do(Select(1)));
    }
    if keys.just_pressed(KeyCode::KeyU) {
        return Some(Do(Upgrade));
    }
    if keys.just_pressed(KeyCode::KeyC) {
        return Some(Do(Finish((w.finish + 1) % 3)));
    }
    let pointer = scene_pointer(&input.pointer, &input.touches);
    let cursor = pointer.position;
    let canvas = cursor.is_some_and(|p| overlay::in_scene(input, p, s));
    let pick = pointer
        .start
        .or(cursor)
        .filter(|&p| overlay::in_scene(input, p, s));
    s.hot = if let Some(p) = pick {
        if let Some(t) = s.targets.iter().find(|t| t.plate_contains(p)) {
            if let Point::Directory(panel::Part::Switch(i)) = t.point {
                // The printed label only selects. Throwing a previously chosen
                // breaker requires a deliberate tap on the lever or its button.
                let branch = w.board.switch(i);
                Some(Target {
                    action: Do(SelectCircuit(branch)),
                    ..*t
                })
            } else {
                Some(*t)
            }
        } else {
            s.targets
                .iter()
                .filter(|t| t.pos.distance(p) <= t.radius)
                .min_by(|a, b| {
                    a.pos
                        .distance_squared(p)
                        .total_cmp(&b.pos.distance_squared(p))
                })
                .copied()
        }
    } else {
        None
    };
    if canvas && input.wheel.delta.y != 0. {
        let k = if input.wheel.unit == MouseScrollUnit::Line {
            0.12
        } else {
            0.003
        };
        s.zoom = (s.zoom * (-input.wheel.delta.y * k).exp()).clamp(0.53, 1.7);
    }
    if let Some(p) = pointer.start.filter(|_| pick.is_some()) {
        s.drag = Some(Drag {
            origin: p,
            position: p,
            dragged: false,
            target: s.hot,
        });
    }
    if let Some(drag) = &mut s.drag {
        let p = cursor.unwrap_or(drag.position);
        let d = p - drag.position;
        drag.position = p;
        let length = p.distance(drag.origin) / input.scale.0.max(0.1);
        drag.dragged |= length > 12.;
        let pull_switch = drag
            .target
            .filter(|t| t.action == Do(Switch))
            .and_then(|t| t.stroke)
            .map(|stroke| switch_pull(p - drag.origin, stroke, input.scale.0.max(0.1)));
        let slide = drag
            .target
            .filter(|t| {
                matches!(
                    t.action,
                    Do(Drawer(_) | Filter | KnockFilter(_) | BranchGuard | ModuleSwitch(_))
                )
            })
            .and_then(|t| t.stroke)
            .map(|stroke| switch_pull(p - drag.origin, stroke, input.scale.0.max(0.1)));
        if !pointer.pressed || pointer.released {
            let tap = !drag.dragged && length <= 12.;
            let target = drag.target;
            s.drag = None;
            if let Some(t) = target
                && canvas
                && pointer.released
                && (tap
                    || pull_switch.or(slide).is_some_and(|amount| amount >= 1.)
                    || (length > 12.
                        && matches!(
                            t.action,
                            Do(Door
                                | RearDoor
                                | Remove
                                | Fit
                                | Refit
                                | Barriers
                                | Directory
                                | Shield)
                        )))
            {
                // A tap knocks one section. A committed stroke across
                // the element uses the brush, even on the same target.
                return Some(if !tap && matches!(t.action, Do(KnockFilter(_))) {
                    Do(CleanFilter)
                } else {
                    t.action
                });
            }
            s.preview = None;
        } else if let Some(Target {
            action: Do(action), ..
        }) = drag.target
        {
            if let Some(amount) = pull_switch {
                if amount >= 1. && !s.preview.as_ref().is_some_and(|p| p.progress() >= 0.5) {
                    s.feedback = Some(Click::Detent);
                }
                s.preview = switch_preview(&s.order.work, amount);
            } else if let Some(amount) = slide {
                let stop = match action {
                    ModuleSwitch(_) => 0.499,
                    KnockFilter(_) => 0.919,
                    _ => 0.689,
                };
                if amount >= 1. && !s.preview.as_ref().is_some_and(|p| p.progress() >= stop) {
                    s.feedback = Some(Click::Detent);
                }
                let motion = if matches!(action, KnockFilter(_)) {
                    CleanFilter
                } else {
                    action
                };
                s.preview = if amount > 0. {
                    pull(&s.order.work, motion, 7. + 146. * amount)
                } else {
                    None
                };
            } else {
                s.preview = pull(&s.order.work, action, length);
            }
        } else if drag.target.is_none() {
            s.yaw = (s.yaw - d.x * 0.007).clamp(-1.35, 1.35);
            s.pitch = (s.pitch + d.y * 0.005).clamp(-0.4, 0.85);
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;
    use kilowatt_tycoon::resources::{SiteArchetype, SiteId, SiteState};

    #[test]
    fn a_quick_tap_or_brush_stroke_survives_a_single_slow_frame() {
        use TouchPhase::{Canceled, Ended, Moved, Started};
        use bevy::input::touch::{TouchInput, TouchPhase, touch_screen_input_system};

        let mut app = App::new();
        app.init_resource::<Touches>()
            .add_message::<TouchInput>()
            .add_systems(Update, touch_screen_input_system);
        let a = vec2(180., 150.);
        let b = vec2(420., 138.);
        let cursor = GamePointer {
            screen_position: Some(Vec2::ZERO),
            ..default()
        };
        let mut frame = |events: &[(u64, TouchPhase, Vec2)]| {
            for &(id, phase, position) in events {
                app.world_mut().write_message(TouchInput {
                    phase,
                    window: Entity::PLACEHOLDER,
                    position,
                    force: None,
                    id,
                });
            }
            app.update();
            scene_pointer(&cursor, app.world().resource::<Touches>())
        };
        let tap = frame(&[(0, Started, a), (0, Ended, a)]);
        assert_eq!((tap.start, tap.position), (Some(a), Some(a)));
        assert!(tap.released && !tap.pressed);
        let brush = frame(&[(1, Started, a), (1, Moved, b), (1, Ended, b)]);
        assert_eq!((brush.start, brush.position), (Some(a), Some(b)));
        assert!(brush.released && !brush.pressed);
        // The next frame has no deferred tap or replay.
        assert!(frame(&[]).start.is_none());
        let held = frame(&[(2, Started, a)]);
        assert_eq!(held.start, Some(a));
        assert!(held.pressed);
        let last = frame(&[(2, Moved, b), (2, Ended, b)]);
        assert_eq!((last.start, last.position), (None, Some(b)));
        assert!(last.released);
        let pinch = frame(&[(3, Started, a), (4, Started, b)]);
        assert!(!pinch.pressed && pinch.start.is_none());
        let cancelled = frame(&[(3, Canceled, a), (4, Ended, b)]);
        assert!(!cancelled.released && cancelled.start.is_none());
    }

    #[test]
    fn a_brush_cue_only_promises_a_sweep_inside_the_work_area_after_the_detent() {
        let origin = vec2(105., 180.);
        let canvas = Rect::new(0., 30., 410., 305.);
        let mut drag = Drag {
            origin,
            position: origin,
            dragged: false,
            target: Some(Target {
                action: Do(KnockFilter(0)),
                point: Point::Equipment(cabinet::Part::Pleats(0)),
                pos: origin,
                radius: 12.,
                plate: None,
                stroke: Some(vec2(200., -8.)),
            }),
        };
        assert_eq!(drag.brush_hint(1., canvas), None);
        drag.dragged = true;
        let mut cue = |x| {
            drag.position = origin + vec2(x, 0.);
            drag.brush_hint(1., canvas)
        };
        assert_eq!(cue(80.), Some("Keep swiping right"));
        assert_eq!(cue(180.), Some("Release to clean"));
        assert_eq!(cue(362.), Some("Release to cancel"));
        assert_eq!(cue(-50.), Some("Release to cancel"));
    }

    fn ticket(target: usize) -> Work {
        let site = SiteState::new(
            SiteId(1),
            SiteArchetype::ParkingLot,
            "First Street".into(),
            500.,
            1.,
            1,
            (8, 8),
        );
        let c = Charger::default();
        let mut w = Work::new(
            &c,
            Quote::new(&c, &site, target, false),
            false,
            Board::new(2, 2, 0),
        );
        assert_eq!(w.count, 2);
        w.arrive(Bay);
        w
    }

    #[test]
    fn browsing_the_quote_never_dispatches_or_changes_hidden_options() {
        let w = ticket(0);
        for page in [QuotePage::Parts, QuotePage::Customize] {
            let mut keys = ButtonInput::default();
            for action in [Hire, Hero, Exit, AfterVisit, Do(Plan(ServiceTask::Filter))] {
                assert_eq!(browse(page, &w, &keys, Some(action)), None);
            }
            keys.press(KeyCode::KeyT);
            keys.press(KeyCode::Digit1);
            assert_eq!(browse(page, &w, &keys, None), None);
            keys.press(KeyCode::Enter);
            assert_eq!(browse(page, &w, &keys, Some(Hire)), Some(BackToQuote));
        }
        let mut keys = ButtonInput::default();
        keys.press(KeyCode::KeyU);
        assert_eq!(browse(QuotePage::Parts, &w, &keys, None), None);
        assert_eq!(
            browse(QuotePage::Customize, &w, &keys, None),
            Some(Do(Upgrade))
        );
    }

    fn act(w: &mut Work, a: Action, funds: f32) {
        w.act(a, funds, || panic!("a suggested action risked exposure"))
            .unwrap();
        w.tick(w.remaining);
        if let Some(target) = w.walking {
            w.arrive(target);
        }
    }

    fn pack(mut w: Work, mut selected: bool) {
        let parts = w.parts;
        for _ in 0..40 {
            if w.can_cancel() {
                act(&mut w, Cancel, 0.);
                assert_eq!(parts, w.parts);
                assert_eq!(w.status, Status::Cancelled);
                return;
            }
            let a = suggest(&w, selected, true);
            selected |= matches!(a, SelectCircuit(_));
            act(&mut w, a, 0.);
        }
        panic!("no way back to original hardware at {w:?}");
    }

    #[test]
    fn zero_balance_exit_at_every_step_and_every_head() {
        for i in [0, 1] {
            let mut w = ticket(i);
            let mut selected = false;
            for _ in 0..40 {
                pack(w.clone(), selected);
                let a = suggest(&w, selected, false);
                selected |= matches!(a, SelectCircuit(_));
                act(&mut w, a, 10_000.);
                if w.complete() {
                    break;
                }
            }
            assert_eq!(w.status, Status::HandedBack);
            assert_eq!(w.test, Test::Loaded);
            assert!(w.slots[i].purchased && !w.slots[1 - i].purchased);
        }
    }

    #[test]
    fn a_repair_without_lockout_only_needs_the_panel_if_protection_trips() {
        let mut w = ticket(0);
        for a in [Suspend, Barriers, Door] {
            act(&mut w, a, 0.);
        }
        assert_eq!(w.status, Status::Warning);
        for a in [
            ContinueLive,
            Shield,
            Guide,
            Retainer,
            Remove,
            Fit,
            Guide,
            Retainer,
        ] {
            w.act(a, 10_000., || 0.8).unwrap();
            w.tick(w.remaining);
        }
        // Compare the same repair with and without a trip on the last exposure.
        for (roll, tripped) in [(0.8, false), (0.08, true)] {
            let mut job = w.clone();
            job.act(Shield, 0., || roll).unwrap();
            job.tick(job.remaining);
            if tripped {
                assert_eq!(job.status, Status::Incident(Incident::Trip));
                act(&mut job, Back, 0.);
            }
            act(&mut job, Door, 0.);
            assert!(job.skipped_check() && !job.verified);
            assert_eq!(job.off, tripped);
            if tripped {
                assert_eq!(suggest(&job, false, false), Go(Panel));
                assert!(job.act(Action::Startup, 0., || panic!()).is_err());
            } else {
                for next in [Action::Startup, LoadTest, Barriers, HandBack] {
                    assert_eq!(suggest(&job, false, false), next);
                    act(&mut job, next, 0.);
                    assert_eq!(job.location, Bay);
                }
                assert_eq!(job.status, Status::HandedBack);
            }
        }
    }

    #[test]
    fn lever_follows_the_camera_and_only_commits_on_release() {
        let path = vec2(-32., 76.);
        for scale in [0.7, 1., 2.] {
            assert_eq!(switch_pull(path, path, scale), 1.);
            assert_eq!(switch_pull(-path, path, scale), 0.);
            assert_eq!(switch_pull(path.perp(), path, scale), 0.);
            assert_eq!(switch_pull(-path, -path, scale), 1.);
            assert_eq!(switch_pull(path.normalize() * 5. * scale, path, scale), 0.);
        }
        let mut w = ticket(0);
        assert!(switch_preview(&w, 1.).is_none());
        for a in [Suspend, Barriers, Go(Panel), Directory] {
            act(&mut w, a, 0.);
        }
        let p = switch_preview(&w, 1.).unwrap();
        assert!(p.off && p.progress() <= 0.5 && panel::stroke(p.progress()) < 0.5);
        assert!(switch_preview(&w, 0.).is_none());
        assert!(!w.off && w.powered());
        act(&mut w, Switch, 0.);
        assert!(!switch_preview(&w, 1.).unwrap().off);
        act(&mut w, Lock, 0.);
        assert!(switch_preview(&w, 1.).is_none());
    }

    #[test]
    fn a_reversed_sweep_or_branch_pull_never_charges_or_changes_the_rack() {
        let mut w = ticket(0);
        w.power.rack.filter.zones = [0.8; 3];
        assert!(pull(&w, Filter, 138.).is_none());
        for a in [
            Suspend,
            Barriers,
            Go(Panel),
            Directory,
            Switch,
            Lock,
            Tag,
            Go(Bay),
            Check,
            Door,
        ] {
            act(&mut w, a, 0.);
        }
        assert_eq!(suggest(&w, true, false), Filter);
        // An old element can have only embedded dirt. A free hint must
        // neither auto-buy a replacement nor loop on the empty tray.
        let mut old = w.clone();
        old.power.task = ServiceTask::Filter;
        old.power.rack.filter.embedded = 0.8;
        assert_eq!(suggest(&old, true, false), Filter);
        act(&mut old, Filter, 0.);
        assert_eq!(suggest(&old, true, false), Filter);
        act(&mut old, Filter, 0.);
        assert_eq!(suggest(&old, true, false), Door);
        assert_eq!(old.parts, 0.);
        act(&mut w, Filter, 0.);
        let p = pull(&w, CleanFilter, 94.).unwrap();
        assert!(p.power.filter_cleaned && p.progress() > 0. && p.remaining > 0.);
        assert!(!w.power.filter_cleaned && w.power.rack.filter_due());
        assert!(pull(&w, RearDoor, 56.).is_none());
        pack(w.clone(), true);
        for a in [CleanFilter, Filter, RearDoor, BranchGuard] {
            act(&mut w, a, 0.);
        }
        assert!(pull(&w, Drawer(0), 55.).is_none());
        let p = pull(&w, ModuleSwitch(0), 200.).unwrap();
        assert!(p.power.rack.modules[0].isolated);
        assert!(!w.power.rack.modules[0].isolated);
        assert_eq!(w.parts, 0.);
        assert_eq!(w.exposures, 0);
        pack(w, true);
    }
    #[test]
    fn unfinished_drags_neither_purchase_nor_expose_the_worker() {
        let mut w = ticket(0);
        assert!(pull(&w, Door, 100.).is_none());
        for a in [
            Suspend,
            Barriers,
            Go(Panel),
            Directory,
            Switch,
            Lock,
            Tag,
            Go(Bay),
            Check,
            Door,
            Shield,
            Guide,
            Retainer,
        ] {
            act(&mut w, a, 0.);
        }
        let preview = pull(&w, Remove, 85.).unwrap();
        assert!(preview.progress() > 0. && preview.progress() < 0.5);
        assert_eq!(w.slots[0].assembly, Assembly::Original);
        assert!(pull(&w, Remove, 2.).is_none());
        act(&mut w, Remove, 0.);
        let before = w.ticket_step;
        let preview = pull(&w, Fit, 160.).unwrap();
        assert_eq!(preview.slots[0].assembly, Assembly::Replacement);
        assert!(!preview.slots[0].purchased);
        assert!(w.act(Fit, 0., || panic!()).is_err());
        assert_eq!(w.slots[0].assembly, Assembly::Empty);
        assert_eq!(w.ticket_step, before);
        assert_eq!(w.parts, 0.);
        act(&mut w, Guide, 0.);
        assert_eq!(suggest(&w, true, false), Guide);
        pack(w, true);
    }
}
