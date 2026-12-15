//! The visible part, labelled button and keyboard perform the same action.
//! Suggestions never advance work automatically.
use super::*;
use Action::*;
use ButtonAction::*;
use Location::*;

// One reversible action per gesture, even when the operator needs to
// put the original assemblies back with no money left for the new kit.
fn suggest(w: &Work, chosen: bool, packing: bool) -> Action {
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
        slot.assembly == Assembly::Original && w.head == w.quote.target && !w.power.power_only
    };
    if w.location == Panel {
        let done = if handback {
            !w.off
        } else {
            w.verified && !w.powered() && !w.local_trip
        };
        if done {
            if w.directory { Directory } else { Go(Bay) }
        } else if !w.directory {
            Directory
        } else if !w.off {
            if !chosen || w.circuit == Circuit::Neighbour {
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
        } else if !w.verified {
            Check
        } else {
            Go(Bay)
        }
    } else if w.door {
        if let Some(i) = w.power.drawer {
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
            } else if !packing && !new && !w.power.power_only {
                Select(w.quote.target)
            } else {
                Shield
            }
        } else if !packing && let Some(i) = w.power.next_drawer() {
            Drawer(i)
        } else if !packing && w.power.power_only && !new {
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
        Go(Panel)
    } else {
        Door
    }
}

impl Session {
    pub(in crate::live) fn primary(&self) -> Option<ButtonAction> {
        let w = self.work();
        if self.fatal() {
            return Some(if self.retry { Retry } else { Menu });
        }
        if w.complete() {
            return Some(Exit);
        }
        if self.paused {
            return Some(Resume);
        }
        if self.briefing {
            return (self.occupancy == BayStatus::Free)
                .then_some(Dispatch(self.tech_first && self.tech_available));
        }
        if self.travelling() || w.remaining > 0. {
            return None;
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
        if w.power.drawer.is_some() {
            return Some(Do(suggest(w, self.chosen, self.packing)));
        }
        if self.detail == Some(cabinet::Part::Rack)
            && !w.shield_out
            && let a @ Drawer(_) = suggest(w, self.chosen, self.packing)
        {
            return Some(Do(a));
        }
        if self.detail.is_some() {
            return Some(Return);
        }
        if self.packing && w.can_cancel() {
            return Some(Exit);
        }
        Some(Do(suggest(w, self.chosen, self.packing)))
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
            if self.hold.is_some() {
                list.push(Hold);
            }
            if w.can_cancel() {
                list.push(Exit);
            } else if w.status == Status::Working {
                list.push(Pack);
            }
            return list;
        }
        if self.briefing {
            if let BayStatus::Occupied(visitor, _) = self.occupancy {
                list.push(SendAway(visitor));
            } else if self.tech_available && self.occupancy == BayStatus::Free {
                list.push(Dispatch(!self.tech_first));
            }
            list.push(Exit);
            return list;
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
                    if w.neighbour {
                        for c in [Circuit::Bay, Circuit::Neighbour, Circuit::Both] {
                            if w.circuit != c || !self.chosen {
                                push(SelectCircuit(c));
                            }
                        }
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
                // CHECK is a real control, even while its prerequisites
                // are missing. An early press reports what blocked it.
                push(Check);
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
                push(Go(Panel));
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
        list
    }

    pub(super) fn label(&self, action: ButtonAction) -> String {
        self.label_for(action, self.work())
    }
    pub(super) fn label_for(&self, action: ButtonAction, w: &Work) -> String {
        let lead = HEAD[w.head];
        match action {
            Dispatch(false) => return format!("Work as {}", host::call_sign(self.worker)),
            Dispatch(true) => "Control technician",
            SendAway(_) => return format!("Send driver away    {} rep", BayStatus::REPUTATION),
            Guidance if self.guided => "Hide hints",
            Guidance => "Show hints",
            Pause => "Pause",
            Apply if self.tool.is_some_and(|t| t.align()) => "Press into place",
            Apply => "Hold to tighten",
            Shift(-1) => "Move left",
            Shift(_) => "Move right",
            PutDown => "Put down",
            Resume => "Resume job",
            Pack if self.packing => "Keep working on repair",
            Pack => "Guide me through packing up",
            Hold => self.hold.unwrap_or("Save job"),
            Overview => "Lot view",
            Return if self.rack_open() => "Back to the cabinet",
            Return => "Back to the job",
            Retry => "Retry from morning",
            Menu if self.practice => "Retry practice",
            Menu => "Company menu",
            Exit if self.briefing => "Back to station",
            Exit if self.paused || self.packing => "Leave job unfinished",
            Exit => "Return to station",
            Inspect(cabinet::Part::Rack) => "Inspect power rack",
            Inspect(_) => "Inspect",
            Do(a) => match a {
                PowerJob if w.power.power_only => "Service a cable",
                PowerJob => "Service power rack",
                Drawer(i) if w.power.drawer == Some(i) => return format!("Stow module P{}", i + 1),
                Drawer(i) => {
                    return format!(
                        "Pull P{}    ·    {}",
                        i + 1,
                        w.power.rack.modules[i].condition()
                    );
                }
                ModuleSwitch(i) => w.power.switching(i),
                ReplaceModule(i) => {
                    return format!("New P{}    ·    ${:.0}", i + 1, w.power.spec.module_price());
                }
                Suspend => "Stop bookings",
                Barriers if w.barriers => "Clear barriers",
                Barriers => "Place barriers",
                Go(Bay) => return format!("Walk to bay {:02}", self.number),
                Go(Panel) if w.off && (w.serviced() || self.packing) => {
                    "Walk to panel   ·   Restore"
                }
                Go(Panel) => "Walk to panel",
                Directory if w.directory => "Close panel door",
                Directory => "Open panel door",
                SelectCircuit(Circuit::Bay) => return format!("Select bay {:02}", self.number),
                SelectCircuit(Circuit::Neighbour) => {
                    return format!("Select bay {:02}", self.other.unwrap_or(0));
                }
                SelectCircuit(Circuit::Both) => "Select shared feed",
                Switch if w.off => "Restore power",
                Switch if w.circuit == Circuit::Both => "Switch off both bays",
                Switch => {
                    return format!(
                        "Switch off bay {:02}",
                        if w.circuit == Circuit::Bay {
                            self.number
                        } else {
                            self.other.unwrap_or(0)
                        }
                    );
                }
                Lock if w.lock => "Remove personal lock",
                Lock => "Fit personal lock",
                Tag if w.tag => "Collect tag",
                Tag => "Sign and attach tag",
                Check if w.verified => "Verify again",
                Check => "Verify isolation",
                Door if w.door => "Latch cabinet door",
                Door => "Open service door",
                ContinueLive => "Accept fatal risk",
                Back if w.status == Status::Warning => "Back to safety",
                Back => "Acknowledge incident",
                Shield if w.shield_out => "Refit cover",
                Shield if !w.power.power_only && !w.serviced() && !self.packing => {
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
                Refit if w.head == w.quote.target && !self.packing => {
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
            Do(SelectCircuit(c)) => Some(Point::Directory(P::Switch(c.index()))),
            Do(Switch) => Some(Point::Directory(P::Switch(w.circuit.index()))),
            Do(Directory) => Some(Point::Directory(P::Door)),
            Do(Lock) => Some(Point::Directory(P::Lock)),
            Do(Tag) => Some(Point::Directory(P::Tag)),
            Do(Check) => Some(Point::Directory(P::Verify)),
            Do(Go(Bay)) => Some(Point::Cabinet),
            Do(Suspend) => Some(Point::Equipment(C::Display)),
            Do(Action::Startup | LoadTest) => Some(Point::Equipment(C::Reader)),
            Do(Go(Panel)) => Some(Point::Panel),
            Do(Barriers) => Some(Point::Barricade),
            Do(Door | ContinueLive) => Some(Point::Equipment(C::Door)),
            Do(Shield) => Some(Point::Equipment(C::Shield)),
            Do(Drawer(i)) => Some(Point::Equipment(C::Module(i))),
            Do(ReplaceModule(i)) => Some(Point::Equipment(C::ModuleCore(i))),
            Do(ModuleSwitch(i)) => Some(Point::Equipment(C::ModuleControl(i))),
            Do(Retainer | Slip) => Some(Point::Equipment(C::Retainer(i))),
            Do(Guide) => Some(Point::Equipment(C::Guide(i))),
            Do(Remove | Seat) => Some(Point::Equipment(C::Cassette(i))),
            Do(Select(j)) => Some(Point::Equipment(C::Cassette(j))),
            Do(Fit | FitProud) => Some(Point::Equipment(C::Spare(i))),
            Do(Refit) => Some(Point::Equipment(C::Old(i))),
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
        Drawer(i)
            if w.door
                && !w.shield_out
                && w.verified
                && i < w.power.spec.count
                && w.power.drawer.is_none_or(|j| i == j) =>
        {
            pose.power.drawer = w.power.drawer.is_none().then_some(i);
        }
        Door if (w.verified || w.door) && !w.shield_out => pose.door = !w.door,
        Shield
            if w.verified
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
    let limit = if matches!(action, Remove | Fit | Refit) {
        0.46
    } else {
        0.69
    };
    let progress = ((length - 7.) / 146.).clamp(0., 1.) * limit;
    pose.remaining = action.duration() * (1. - progress);
    pose.last = Some(action);
    Some(pose)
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
    if s.tool.is_some() && !s.paused {
        if keys.just_pressed(KeyCode::KeyP) || clicked == Some(Pause) {
            return Some(Pause);
        }
        return s.manipulate(input, clicked, esc);
    }
    if esc || keys.just_pressed(KeyCode::KeyP) {
        return Some(if s.paused {
            Resume
        } else if s.briefing && esc {
            Exit
        } else if s.wide || s.detail.is_some() {
            Return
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
    if let Some(action) = clicked {
        return Some(action);
    }
    if s.briefing && !s.paused && s.occupancy != BayStatus::Free {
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
            let a = s.actions().1.get(i).copied();
            return a;
        }
    }
    if s.paused || s.incident() || s.travelling() {
        return None;
    }
    if keys.just_pressed(KeyCode::KeyV) {
        return Some(if s.wide { Return } else { Overview });
    }
    if keys.just_pressed(KeyCode::KeyF) {
        return Some(Return);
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
    let cursor = input.pointer.screen_position;
    let canvas = cursor.is_some_and(|p| overlay::in_scene(input, p));
    s.hot = if canvas {
        let p = cursor.unwrap();
        s.targets
            .iter()
            .filter(|t| t.pos.distance(p) <= t.radius)
            .min_by(|a, b| a.pos.distance(p).total_cmp(&b.pos.distance(p)))
            .copied()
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
    if canvas
        && input.pointer.just_pressed
        && let Some(p) = cursor
    {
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
        if !input.pointer.pressed || input.pointer.just_released {
            let tap = !drag.dragged && length <= 12.;
            let target = drag.target;
            s.drag = None;
            if let Some(t) = target
                && canvas
                && input.pointer.just_released
                && (tap
                    || (length > 12.
                        && matches!(
                            t.action,
                            Do(Door
                                | Remove
                                | Fit
                                | Refit
                                | Barriers
                                | Directory
                                | Shield
                                | Drawer(_))
                        )))
            {
                return Some(t.action);
            }
            s.preview = None;
        } else if let Some(Target {
            action: Do(action), ..
        }) = drag.target
        {
            s.preview = pull(&s.order.work, action, length);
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
        let mut w = Work::new(&c, Quote::new(&c, &site, target, false), false, true);
        assert_eq!(w.count, 2);
        w.arrive(Bay);
        w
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
            Check,
            Go(Bay),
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
