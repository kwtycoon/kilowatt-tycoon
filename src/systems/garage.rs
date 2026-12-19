//! Physical service of one installed cable assembly. One accepted gesture
//! mutates a work order once. The renderer can animate or revisit that
//! gesture without spending again or sampling another incident.
//!
//! This is fictional game hardware. The probabilities are game tuning.
use crate::{
    components::{Charger, FaultType, LeadWear},
    resources::{
        BuildTool, ChargerPadType, RepairRequestId, SiteState, Spare, TECHNICIAN_HOURLY_RATE,
        WarrantyTier,
    },
};
use serde::{Deserialize, Serialize};

#[cfg(feature = "graphics")]
use crate::resources::GameState;
mod modules;
pub mod voltage;
pub use crate::components::{ServiceHold, ServiceTask};
pub use modules::RackJob;
#[cfg(feature = "graphics")]
mod settlement;
#[cfg(feature = "graphics")]
pub use settlement::*;
#[cfg(all(test, feature = "graphics"))]
mod tests;

pub const GUIDE_PRICE: f32 = 85.;
pub const HEAD: [&str; 2] = ["A", "B"];

/// Only these factory configurations are sold. Both leads share one meter.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Wiring {
    #[default]
    Original,
    Nacs,
    Mixed,
}

impl Wiring {
    fn original(&self) -> bool {
        *self == Self::Original
    }

    pub fn choices(tool: BuildTool) -> &'static [Self] {
        use BuildTool::*;
        match tool {
            ChargerL2 | ChargerDCFC100 => &[Self::Original, Self::Nacs],
            ChargerDCFC150 | ChargerDCFC350 => &[Self::Original, Self::Mixed, Self::Nacs],
            _ => &[Self::Original],
        }
    }

    pub fn label(self, tool: BuildTool) -> &'static str {
        match self {
            Self::Original if tool == BuildTool::ChargerL2 => "J1772",
            Self::Original if tool == BuildTool::ChargerMCS1000 => "MCS",
            Self::Original => "CCS1",
            Self::Mixed => "CCS1 + NACS",
            Self::Nacs => "NACS",
        }
    }

    pub fn configure(self, base: ChargerPadType) -> ChargerPadType {
        use ChargerPadType::*;
        match (base.cabinet(), self) {
            (L2, Self::Nacs) => L2Nacs,
            (DCFC100, Self::Nacs) => DCFC100Nacs,
            (DCFC150, Self::Nacs) => DCFC150Nacs,
            (DCFC350, Self::Nacs) => DCFC350Nacs,
            (DCFC150, Self::Mixed) => DCFC150Mixed,
            (DCFC350, Self::Mixed) => DCFC350Mixed,
            (other, _) => other,
        }
    }
}

/// Selection for the next purchase. Each placement copies its own kit so
/// changing the toolbar cannot recolour equipment awaiting entity creation.
#[derive(
    bevy::prelude::Resource, Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize,
)]
pub struct Kit {
    #[serde(default, skip_serializing_if = "Wiring::original")]
    pub wiring: Wiring,
    pub finish: u8,
    pub swivel: bool,
}

impl Kit {
    pub fn wiring_price(self, tool: BuildTool) -> i32 {
        let Some(model) = tool.charger_model() else {
            return 0;
        };
        let leads = self.wiring.configure(model).lead_set();
        let nacs = (0..leads.count())
            .filter(|&i| leads.standard(i) == crate::components::ConnectorStandard::Nacs)
            .count() as i32;
        nacs * if model.is_dcfc() { 750 } else { 125 }
    }

    pub fn price(self, tool: BuildTool) -> i32 {
        let count = tool.charger_model().map_or(0, |m| m.lead_set().count()) as i32;
        tool.cost()
            + self.wiring_price(tool)
            + if self.swivel {
                count * GUIDE_PRICE as i32
            } else {
                0
            }
    }

    pub(crate) fn install<O>(self, c: &mut kwt_engine::charger::Charger<O>) {
        c.connectors.finish = if self.finish <= 2 { self.finish } else { 0 };
        let count = c.lead_count();
        c.connectors.reinforced_guide = std::array::from_fn(|i| self.swivel && i < count);
    }
}

/// Consumed exactly once by the scene sync, keyed within the owning site.
#[derive(Clone, Copy, Debug, Serialize, Deserialize)]
pub(crate) struct Purchase {
    pub pad: (i32, i32),
    pub model: ChargerPadType,
    pub kit: Kit,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Location {
    Bay,
    Panel,
}

mod board;
pub use board::{Board, Circuit, electrical};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Assembly {
    #[default]
    Original,
    Empty,
    Replacement,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Slot {
    pub assembly: Assembly,
    pub loose: bool,
    pub free: bool,
    pub purchased: bool,
    /// A paid replacement stopped short of the end of its rails.
    #[serde(default)]
    pub proud: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Incident {
    Trip,
    Damage,
    Injury,
    Fatal,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Test {
    #[default]
    Pending,
    Failed(&'static str),
    Startup,
    Loaded,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Status {
    #[default]
    Working,
    /// The player must choose a separate, explicit action.
    Warning,
    Incident(Incident),
    HandedBack,
    Cancelled,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Action {
    Select(usize),
    Plan(ServiceTask),
    RearDoor,
    BranchGuard,
    Filter,
    KnockFilter(usize),
    CleanFilter,
    ReplaceFilter,
    Drawer(usize),
    ModuleSwitch(usize),
    ReplaceModule(usize),
    Finish(u8),
    Upgrade,
    Suspend,
    Barriers,
    Go(Location),
    Directory,
    SelectCircuit(Circuit),
    Switch,
    Lock,
    Tag,
    Check,
    /// Stand down a superseded repair without transferring its parts to a
    /// replacement cabinet. The original lock stays on for owner release.
    Secure,
    Door,
    ContinueLive,
    Back,
    Shield,
    Retainer,
    Guide,
    Remove,
    Fit,
    FitProud,
    Seat,
    Slip,
    Refit,
    Startup,
    LoadTest,
    HandBack,
    Cancel,
}

impl Action {
    /// Time for the gesture to read clearly, independent of frame rate.
    pub fn duration(self) -> f32 {
        use Action::*;
        match self {
            Select(_) | SelectCircuit(_) | Finish(_) | Upgrade | Back | Plan(_) => 0.,
            Drawer(_) | Filter => 1.25,
            RearDoor => 2.1,
            BranchGuard => 0.82,
            KnockFilter(_) => 0.58,
            CleanFilter => 1.6,
            ReplaceFilter => 2.15,
            ModuleSwitch(_) => 0.72,
            ReplaceModule(_) => 1.9,
            Go(_) => 0., // Worker travel has its own actual route.
            Check => voltage::VoltageTest::new(true, false, false).duration(),
            Secure => 2.5,
            Startup => 1.7,
            LoadTest => 2.8,
            Directory | Door | ContinueLive => 1.35,
            Shield => 1.65,
            Remove | Fit | FitProud | Refit => 2.1,
            Seat => 0.64,
            Slip => 0.5,
            Guide | Retainer | Switch | Lock | Tag => 0.86,
            Barriers => 0.75,
            _ => 0.48,
        }
    }
}

/// Kept with the ticket so changes in a site setting cannot change the
/// price after authorization, or transfer the warranty to another lead.
#[derive(Clone, Copy, Debug, Serialize, Deserialize)]
pub struct Quote {
    pub fault: Option<FaultType>,
    pub occurred: Option<f32>,
    pub request: Option<RepairRequestId>,
    pub target: usize,
    pub prepaid: bool,
    pub warranty: WarrantyTier,
    pub connector: f32,
    pub hardware: f32,
    pub net: f32,
}

impl Quote {
    pub fn hourly_rate(&self) -> f32 {
        TECHNICIAN_HOURLY_RATE * self.warranty.labor_cost_multiplier()
    }

    pub fn new(c: &Charger, site: &SiteState, head: usize, prepaid: bool) -> Self {
        let target = if c.current_fault.is_some() {
            c.service_head()
        } else {
            head.min(c.lead_count() - 1)
        };
        // The ticket prices its target in net. The loose spare is for
        // the other head, which may use a different connector.
        let connector = c.connector_price_for((1 - target).min(c.lead_count() - 1)) as f32;
        let warranty = site.service_strategy.warranty_tier;
        let hardware = c
            .current_fault
            .map_or(c.connector_price_for(target) as f32, |fault| {
                fault.parts_price(c)
            });
        let net = if prepaid {
            0.
        } else {
            hardware
                * c.current_fault
                    .map_or(1., |f| warranty.parts_cost_multiplier(f))
        };
        Self {
            fault: c.current_fault,
            occurred: c.fault_occurred_at,
            request: None,
            target,
            prepaid,
            warranty,
            connector,
            hardware,
            net,
        }
    }
}

/// Only the isolated, untested state can cross a morning boundary. Elapsed
/// labour and accepted mechanical gestures survive, camera and animation
/// state, warnings, incident rolls and successful tests never do.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Work {
    pub quote: Quote,
    #[serde(default)]
    pub power: RackJob,
    #[serde(skip)]
    pub pulse: Option<crate::components::LoadPulse>,
    pub count: usize,
    pub original: [LeadWear; 2],
    pub revision: [u32; 2],
    pub guides: [bool; 2],
    pub stock: [bool; 2],
    pub slots: [Slot; 2],
    pub finish: u8,
    pub head: usize,
    pub tech: bool,
    #[serde(skip)]
    pub status: Status,
    #[serde(skip)]
    pub test: Test,
    pub location: Location,
    #[serde(skip)]
    pub walking: Option<Location>,
    pub suspended: bool,
    pub barriers: bool,
    pub directory: bool,
    #[serde(default)]
    pub board: Board,
    #[serde(default, rename = "neighbour", skip_serializing_if = "Option::is_none")]
    legacy_neighbour: Option<bool>,
    pub circuit: Circuit,
    pub off: bool,
    pub lock: bool,
    pub tag: bool,
    pub verified: bool,
    /// Readings belong to this observation only, never to a saved repair.
    #[serde(skip)]
    voltage: Option<voltage::VoltageTest>,
    /// A saved observation never authorizes work on the next shift.
    #[serde(skip)]
    pub recheck: bool,
    /// A superseded ticket can only be made safe and released by its owner.
    #[serde(skip)]
    pub recovery: bool,
    pub door: bool,
    pub shield_out: bool,
    pub elapsed: f32,
    pub parts: f32,
    pub fees: f32,
    pub interrupted: usize,
    pub trips: usize,
    #[serde(default)]
    pub adjustments: u32,
    pub local_trip: bool,
    pub exposures: usize,
    pub skipped_zone: bool,
    pub ticket_step: u32,
    #[serde(skip)]
    pub last: Option<Action>,
    #[serde(skip)]
    pub remaining: f32,
    #[serde(skip)]
    pub facts: &'static str,
    checked_before_open: bool,
    opened: bool,
}

impl Work {
    pub fn new(c: &Charger, quote: Quote, tech: bool, board: Board) -> Self {
        let guides = c.connectors.reinforced_guide;
        let power = RackJob::new(c, quote.target);
        Self {
            quote,
            power,
            pulse: None,
            tech,
            board,
            legacy_neighbour: None,
            count: c.lead_count(),
            original: c.connectors.heads,
            revision: c.connectors.revision,
            guides,
            stock: guides,
            slots: [Slot::default(); 2],
            finish: c.connectors.finish,
            head: quote.target,
            status: Status::Working,
            test: Test::Pending,
            location: Location::Bay,
            walking: Some(Location::Bay),
            suspended: false,
            barriers: false,
            directory: false,
            circuit: Circuit::Bay,
            off: false,
            lock: false,
            tag: false,
            verified: false,
            voltage: None,
            recheck: false,
            recovery: false,
            door: false,
            shield_out: false,
            elapsed: 0.,
            parts: 0.,
            fees: 0.,
            interrupted: 0,
            trips: 0,
            adjustments: 0,
            local_trip: false,
            exposures: 0,
            skipped_zone: false,
            ticket_step: 0,
            last: None,
            remaining: 0.,
            facts: "Meet the worker at the service door.",
            checked_before_open: false,
            opened: false,
        }
    }

    pub fn complete(&self) -> bool {
        matches!(
            self.status,
            Status::HandedBack | Status::Cancelled | Status::Incident(Incident::Fatal)
        )
    }

    pub fn powered(&self) -> bool {
        !self.local_trip && (!self.off || !self.feeds_ticket())
    }

    pub fn feeds_ticket(&self) -> bool {
        self.board.feeds(self.circuit, self.board.ticket)
    }

    pub fn blocked(&self) -> bool {
        !matches!(self.status, Status::HandedBack | Status::Cancelled)
            && (self.suspended || self.barriers || !self.powered() || self.door || self.opened)
    }

    pub fn tested(&self) -> bool {
        matches!(self.test, Test::Startup | Test::Loaded)
    }

    pub fn skipped_check(&self) -> bool {
        self.opened && !self.checked_before_open
    }

    pub fn labour(&self) -> f32 {
        if self.tech {
            self.elapsed * self.quote.hourly_rate() / 3600.
        } else {
            0.
        }
    }

    /// Only a first installation consumes a spare. Re-seating a paid part
    /// and fitting an original use the assembly already on the work tray.
    pub fn spare_for(&self, action: Action) -> Option<Spare> {
        match action {
            Action::Fit | Action::FitProud if !self.slots[self.head].purchased => {
                Some(Spare::Cable)
            }
            Action::ReplaceModule(_) => Some(Spare::Module),
            Action::ReplaceFilter => Some(Spare::Filter),
            _ => None,
        }
    }

    pub fn next_price(&self) -> f32 {
        if self.slots[self.head].purchased {
            return 0.;
        }
        let price = if self.head == self.quote.target {
            self.quote.net
        } else {
            self.quote.connector
        };
        price
            + if self.stock[self.head] && !self.guides[self.head] {
                GUIDE_PRICE
            } else {
                0.
            }
    }

    pub fn enclosed(&self) -> bool {
        !self.door
            && !self.shield_out
            && self.power.drawer.is_none()
            && !self.power.filter_out
            && !self.power.rear_open
            && !self.power.guard_up
            && self
                .slots
                .iter()
                .all(|s| s.assembly != Assembly::Empty && !s.loose)
    }

    fn hardware_stowed(&self) -> bool {
        self.enclosed()
            && self
                .slots
                .iter()
                .all(|s| (self.recovery || s.assembly == Assembly::Original) && !s.free)
    }

    pub fn can_cancel(&self) -> bool {
        self.hardware_stowed() && !self.off && !self.barriers && !self.lock && !self.tag
    }

    /// The reversible part of leaving a job. The operator still has to
    /// stow the hardware. This path can never fit a part, work inside the
    /// cabinet, open a new outage, acknowledge an incident or pass a test.
    /// Run each step through Desk::act and wait for the movement to finish.
    pub fn exit_step(&self) -> Option<Action> {
        use Action::*;
        use Location::*;
        if self.status != Status::Working || self.recheck || !self.hardware_stowed() {
            return None;
        }
        Some(if (self.off || self.directory) && self.location != Panel {
            Go(Panel)
        } else if self.off {
            if !self.directory {
                Directory
            } else if self.tag {
                Tag
            } else if self.lock {
                Lock
            } else {
                Switch
            }
        } else if self.directory {
            Directory
        } else if self.barriers {
            if self.location != Bay {
                Go(Bay)
            } else {
                Barriers
            }
        } else {
            Cancel
        })
    }

    pub fn recovery_step(&self) -> Option<Action> {
        if !self.recovery || self.complete() {
            return None;
        }
        if self.hardware_stowed() {
            self.exit_step()
        } else if self.location != Location::Bay {
            Some(Action::Go(Location::Bay))
        } else {
            Some(Action::Secure)
        }
    }

    pub fn tick(&mut self, dt: f32) {
        if self.complete() {
            return;
        }
        let measuring = self.measuring().is_some();
        self.elapsed += dt;
        self.remaining = (self.remaining - dt).max(0.);
        if measuring {
            self.advance_voltage_test(dt);
        }
    }

    pub fn progress(&self) -> f32 {
        let d = self.voltage.map_or_else(
            || self.last.map_or(0., Action::duration),
            voltage::VoltageTest::duration,
        );
        if d <= 0. {
            1.
        } else {
            (1. - self.remaining / d).clamp(0., 1.)
        }
    }

    pub fn arrive(&mut self, target: Location) {
        if self.walking != Some(target) {
            return;
        }
        self.walking = None;
        self.location = target;
        self.facts = match target {
            Location::Bay if self.verified => "Isolation verified. The door is ready.",
            Location::Bay if self.tag => "Test inside the rear compartment before servicing.",
            Location::Bay if self.opened => "Check the head you worked on.",
            Location::Bay => "Block the bay, then find its panel.",
            Location::Panel if self.off => "The lock owner is here for handback.",
            Location::Panel => "Match the branch number to the bay.",
        };
    }

    /// Eligibility is tested before drawing a risk sample or spending.
    /// An interrupted pointer gesture is not an attempt.
    pub fn act(
        &mut self,
        action: Action,
        funds: f32,
        roll: impl FnOnce() -> f32,
    ) -> Result<(), &'static str> {
        use Action::*;
        if self.complete() || self.walking.is_some() || self.remaining > 0. {
            return Err("Wait for the current movement.");
        }
        if self.recovery && self.recovery_step() != Some(action) {
            return Err("The job changed. Secure the bay and release the original lock.");
        }
        if self.recheck && action != Check {
            return Err("Verify isolation again at the bay before resuming.");
        }
        if matches!(action, Tag | Lock | Switch) && self.off && !self.enclosed() {
            return Err("Reassemble the cabinet and clear tools before release.");
        }
        match self.status {
            Status::Warning if !matches!(action, Back | ContinueLive | Cancel) => {
                return Err("Choose whether to proceed.");
            }
            Status::Incident(_) if action != Back => return Err("Acknowledge the incident first."),
            Status::Working if matches!(action, Back | ContinueLive) => {
                return Err("No warning to confirm.");
            }
            _ => {}
        }
        let bay = self.location == Location::Bay;
        let at_panel = !bay && self.directory;
        let access = bay && self.door && self.shield_out;
        let head = self.head;
        let slot = self.slots[head];
        let target = self.quote.target;
        let mut exposure = false;
        let note = match action {
            Secure if self.recovery && bay => {
                // Account for the equipment in the crew's custody. Do not
                // install anything or acknowledge the superseding ticket.
                self.power.guard_up = false;
                self.power.rear_open = false;
                self.power.filter_out = false;
                self.power.drawer = None;
                self.shield_out = false;
                self.door = false;
                for slot in &mut self.slots {
                    if slot.assembly == Assembly::Empty {
                        slot.assembly = Assembly::Original;
                    }
                    slot.loose = false;
                    slot.free = false;
                    slot.proud = false;
                }
                "Tools clear. The original lock owner can return to the panel."
            }
            Select(i) if i < self.count && bay => {
                self.head = i;
                if self.quote.fault.is_none()
                    && self.slots.iter().all(|slot| *slot == Slot::default())
                {
                    // A preventative order belongs to the chosen assembly.
                    // Once work has started, inspecting its twin is harmless.
                    self.quote.target = i;
                    "This lead is selected for preventive service."
                } else if i == target {
                    "This is the head on the ticket."
                } else {
                    "Spare head. A swap here will not fix the ticket."
                }
            }
            Plan(task)
                if bay
                    && !self.opened
                    && self.power.spec.count > 0
                    && self.quote.fault.is_none() =>
            {
                self.power.task = task;
                match task {
                    ServiceTask::Cable => "Cable service selected.",
                    ServiceTask::Power => "Power rack inspection selected.",
                    ServiceTask::Filter => "Filter inspection selected. Cleaning is free.",
                }
            }
            RearDoor if bay && self.door && !self.shield_out && self.power.spec.count > 0 => {
                if self.power.guard_up {
                    return Err("Lower the branch guard before closing the rear door.");
                }
                if self.power.filter_out || self.power.drawer.is_some() {
                    return Err("Stow the front tray before going around back.");
                }
                self.power.rear_open = !self.power.rear_open;
                exposure = self.power.rear_open;
                if self.power.rear_open {
                    "Power compartment open. Branch numbers match the drawers."
                } else {
                    "Rear door latched."
                }
            }
            BranchGuard if bay && self.power.rear_open => {
                self.power.guard_up = !self.power.guard_up;
                exposure = true;
                if self.power.guard_up {
                    "Module switches accessible."
                } else {
                    "Branch guard latched."
                }
            }
            Door | Shield | Drawer(_) | Filter if self.power.rear_open => {
                return Err("Close the rear door first.");
            }
            Filter if bay && self.door && !self.shield_out => {
                exposure = true;
                self.power.filter()?
            }
            KnockFilter(i) if bay && self.door && !self.shield_out => {
                exposure = true;
                self.power.knock_filter(i)?
            }
            ReplaceFilter if bay && self.door && !self.shield_out => {
                self.parts += self.power.replace_filter(funds)?;
                exposure = true;
                "Fresh intake filter fitted."
            }
            CleanFilter if bay && self.door && !self.shield_out => {
                exposure = true;
                self.power.clean_filter()?
            }
            Drawer(i) if bay && self.door && !self.shield_out => {
                exposure = true;
                self.power.slide(i)?
            }
            ModuleSwitch(i) if bay && self.door && !self.shield_out => {
                let note = self.power.toggle(i)?;
                if self.quote.fault.is_none() && self.power.task == ServiceTask::Cable {
                    self.power.task = ServiceTask::Power;
                }
                exposure = true;
                note
            }
            ReplaceModule(i) if bay && self.door && !self.shield_out => {
                self.parts += self.power.replace(i, funds)?;
                if self.quote.fault.is_none() && self.power.task == ServiceTask::Cable {
                    self.power.task = ServiceTask::Power;
                }
                exposure = true;
                "New module fitted. Check its output after startup."
            }
            Finish(index) if index < 3 && bay => {
                self.finish = index;
                "Fascia selected. The finish is included."
            }
            Upgrade if bay && !slot.purchased && !self.guides[head] => {
                self.stock[head] = !self.stock[head];
                if self.stock[head] {
                    "Swivel guide selected. Less flex and latch wear."
                } else {
                    "Factory guide selected."
                }
            }
            Suspend if bay && !self.suspended => {
                self.suspended = true;
                "Bookings stopped. The electrical supply is unchanged."
            }
            Barriers if bay && (!self.barriers || !self.door) => {
                self.barriers = !self.barriers;
                if self.barriers {
                    "The work area is marked."
                } else {
                    "The approach is clear."
                }
            }
            Go(to) if self.location != to && !self.door => {
                self.walking = Some(to);
                "Walking to the work area."
            }
            Directory if !bay => {
                // Moving the door must never reset an interlock, change
                // the selected feed, or imply an isolation check.
                self.directory = !self.directory;
                if self.directory {
                    "Check the directory against the number on the ticket."
                } else if self.verified {
                    "Panel closed. The bay remains isolated."
                } else if self.off {
                    "Panel closed. Isolation is unverified."
                } else {
                    "Panel closed. The supply is on."
                }
            }
            SelectCircuit(c) if at_panel && !self.off && self.board.range(c).is_some() => {
                self.circuit = c;
                match c {
                    Circuit::Bay => "Only this bay will lose power.",
                    Circuit::Main => "Main selected. All chargers on this site will lose power.",
                    Circuit::Row(_) if self.feeds_ticket() => {
                        "Row selected. It includes the work bay."
                    }
                    Circuit::Row(_) => "Different row selected. The work bay will stay live.",
                    Circuit::Branch(_) => "Different bay selected. The work bay will stay live.",
                }
            }
            Switch if at_panel && !self.lock && !self.tag => {
                self.off = !self.off;
                if self.local_trip {
                    self.local_trip = false;
                    self.off = true;
                    self.circuit = Circuit::Bay;
                }
                self.verified = false;
                if !self.off {
                    "Supply restored. Check the station."
                } else if self.powered() {
                    "Wrong branch. The work bay is still live."
                } else {
                    "Supply switched off. Isolation unverified."
                }
            }
            Lock if at_panel && self.off && !self.tag => {
                self.lock = !self.lock;
                self.verified = false;
                if self.lock {
                    "Personal lock fitted."
                } else {
                    "Owner removed the lock."
                }
            }
            Tag if at_panel && self.lock => {
                self.tag = !self.tag;
                self.verified = false;
                if self.tag {
                    "Tag attached. Return to the charger to test isolation."
                } else {
                    "Owner collected the tag."
                }
            }
            Check if bay && (!self.door || self.recheck) && self.tag && self.lock && self.off => {
                self.verified = false;
                self.voltage = Some(voltage::VoltageTest::new(
                    self.power.spec.count > 0,
                    self.powered(),
                    self.power.rear_open,
                ));
                "Checking for restart and testing for voltage at the bay."
            }
            Door if bay && !self.door && !self.verified => {
                self.status = Status::Warning;
                self.facts = "Unverified equipment. Opening can be fatal.";
                return Ok(());
            }
            Door | ContinueLive if bay && !self.door => {
                self.door = true;
                self.checked_before_open =
                    self.verified && (!self.opened || self.checked_before_open);
                self.opened = true;
                self.skipped_zone |= !self.barriers || !self.suspended;
                self.status = Status::Working;
                self.test = Test::Pending;
                self.pulse = None;
                exposure = true;
                if !self.barriers || !self.suspended {
                    "Unsecured approach. A site callout will be billed."
                } else {
                    "Find the cover above the cable cassettes."
                }
            }
            Back => {
                self.status = Status::Working;
                "Inspect the supply and the work area."
            }
            Door | Shield if self.power.filter_out => {
                return Err("Stow the cooling tray first.");
            }
            Door | Shield if self.power.drawer.is_some() => {
                return Err("Stow the extended power drawer first.");
            }
            Door if bay && self.door && !self.shield_out => {
                self.door = false;
                if self.off {
                    "Door latched. The breaker is still off."
                } else if self.serviced() {
                    "Door latched. Run startup at the charger."
                } else {
                    "Door latched. The supply is on."
                }
            }
            Shield if bay && self.door => {
                if self.shield_out
                    && let Some((i, slot)) = self.slots[..self.count]
                        .iter()
                        .enumerate()
                        .find(|(_, s)| s.loose || s.assembly == Assembly::Empty)
                {
                    return Err(if slot.assembly == Assembly::Empty {
                        [
                            "Slot A is empty. Fit a cassette first.",
                            "Slot B is empty. Fit a cassette first.",
                        ][i]
                    } else {
                        [
                            "Tighten the retainer on cable A first.",
                            "Tighten the retainer on cable B first.",
                        ][i]
                    });
                }
                self.shield_out = !self.shield_out;
                exposure = true;
                if self.shield_out {
                    "The output cassettes are accessible."
                } else {
                    "Cover seated. Close the service door."
                }
            }
            Retainer if access && slot.assembly != Assembly::Empty => {
                self.slots[head].loose = !slot.loose;
                exposure = true;
                if slot.loose {
                    "Retainer seated."
                } else if !slot.free {
                    "Retainer released. The cable guide is still clipped."
                } else {
                    "Retainer released. The cassette can slide out."
                }
            }
            Slip if access && slot.loose && slot.assembly != Assembly::Empty => {
                self.adjustments = self.adjustments.saturating_add(1);
                exposure = true;
                "The tool slipped. The retainer is still loose."
            }
            Guide if access => {
                self.slots[head].free = !slot.free;
                exposure = true;
                if slot.free {
                    "Guide seated. The jacket is supported."
                } else {
                    "Guide released. The cable is unsupported."
                }
            }
            Remove if access && slot.assembly != Assembly::Empty => {
                if !slot.loose {
                    return Err("The captive retainer is still holding it.");
                }
                if !slot.free {
                    return Err("The cable guide is holding the lead.");
                }
                self.slots[head].assembly = Assembly::Empty;
                self.slots[head].proud = false;
                exposure = true;
                "Slot empty. Compare the old part with the spare."
            }
            Fit | FitProud | Refit if access && slot.assembly == Assembly::Empty => {
                if !slot.free {
                    return Err("Release the guide before fitting a cassette.");
                }
                if action != Refit {
                    let price = self.next_price();
                    if price > 0. && (!funds.is_finite() || funds < price) {
                        return Err("Not enough cash. Refit the original or change the kit.");
                    }
                    self.parts += price;
                    self.slots[head].purchased = true;
                    self.slots[head].assembly = Assembly::Replacement;
                } else {
                    self.slots[head].assembly = Assembly::Original;
                }
                self.slots[head].proud = action == FitProud;
                exposure = true;
                if action == FitProud {
                    self.adjustments = self.adjustments.saturating_add(1);
                    "Cassette stopped short. Press it fully into place."
                } else if action == Refit {
                    "Original refitted. Its history is preserved."
                } else {
                    "Replacement seated. Secure the guide and retainer."
                }
            }
            Seat if access
                && slot.proud
                && slot.purchased
                && slot.assembly == Assembly::Replacement =>
            {
                if !slot.loose || !slot.free {
                    return Err("Release the retainer and guide before reseating.");
                }
                self.slots[head].proud = false;
                exposure = true;
                "Cassette seated. Secure the guide and retainer."
            }
            Startup
                if bay
                    && !self.door
                    && self.powered()
                    && self.opened
                    && self.test == Test::Pending =>
            {
                self.test = if self.power.spec.count > 0 && self.power.available_kw() <= 0. {
                    Test::Failed("Rack offline. No module responded at startup.")
                } else if self.slots[0].proud {
                    Test::Failed("Lead A stopped short. Reseat its cassette.")
                } else if self.slots[1].proud {
                    Test::Failed("Lead B stopped short. Reseat its cassette.")
                } else if self.power.task != ServiceTask::Cable && !self.serviced() {
                    Test::Failed(if self.power.task == ServiceTask::Filter {
                        "Intake unchecked. Inspect cooling and pull the filter."
                    } else {
                        "Power rack unchecked. Inspect a drawer first."
                    })
                } else if !self.serviced() {
                    Test::Failed("Original on the ticket. Fit the new assembly.")
                } else {
                    Test::Startup
                };
                self.test_note()
            }
            LoadTest if bay && self.tested() && !self.door && self.powered() => {
                self.test = if let Some(i) = self.slots.iter().position(|s| s.free) {
                    Test::Failed(
                        [
                            "Strain test failed. Clip cable A into its guide.",
                            "Strain test failed. Clip cable B into its guide.",
                        ][i],
                    )
                } else {
                    Test::Loaded
                };
                self.test_note()
            }
            HandBack if bay && self.tested() && !self.door && !self.off && !self.barriers => {
                self.status = Status::HandedBack;
                "Station released. The next driver can book it."
            }
            Cancel if self.can_cancel() => {
                self.status = Status::Cancelled;
                "Job closed. Installed parts and charges stay on the station."
            }
            Remove | Fit | FitProud | Refit | Seat | Retainer | Slip | Guide if !access => {
                return Err("Open the door and lift the cover first.");
            }
            Switch if self.lock => return Err("The disconnect is locked."),
            Door if self.shield_out => return Err("Restore the protective cover first."),
            Go(_) if self.door => return Err("Close the service door before leaving."),
            Check if !bay => {
                return Err("Test isolation at the charger, back at the work bay.");
            }
            Check if self.door => return Err("Close the front service door before testing."),
            Check if !self.off => {
                return Err("The selected feed is still on. Check the bay number at the panel.");
            }
            Check if !self.lock => {
                return Err("Isolation check blocked. The personal lock and tag are missing.");
            }
            Check => return Err("Isolation check blocked. Attach the signed tag to this lock."),
            _ => return Err("That action is unavailable in this position."),
        };
        // A walk-up inspection of a healthy bay can turn into a quick
        // cleaning. A cut or urgently worn lead keeps its own work order.
        if matches!(action, KnockFilter(_) | CleanFilter | ReplaceFilter)
            && self.quote.fault.is_none()
            && self.original[self.quote.target].wear() < LeadWear::URGENT
            && self.slots[self.quote.target].assembly == Assembly::Original
        {
            self.power.task = ServiceTask::Filter;
        }
        self.last = Some(action);
        self.remaining = if let Some(meter) = self.voltage.filter(|_| action == Check) {
            meter.duration()
        } else {
            self.voltage = None;
            action.duration()
        };
        self.ticket_step += 1;
        self.facts = note;
        if exposure && !self.verified {
            self.expose(roll);
        }
        if self.complete() || matches!(self.status, Status::Incident(_)) {
            self.remaining = 0.;
        }
        Ok(())
    }

    fn test_note(&self) -> &'static str {
        match self.test {
            Test::Failed(reason) => reason,
            Test::Startup => "Startup passed. Run a load test to check the guide.",
            Test::Loaded => "Loaded, held and released. No customer charge.",
            Test::Pending => "Run the station checks.",
        }
    }

    /// Sample once per physical action. No roll for reading a label, opening
    /// a menu, an already isolated branch, or extra frames of an animation.
    fn expose(&mut self, roll: impl FnOnce() -> f32) {
        let outcome = if !self.powered() {
            // An unsecured branch can be restored by another worker. A
            // missing signature by itself never creates electrical energy.
            if self.lock && self.feeds_ticket() || self.local_trip {
                return;
            }
            let x = roll();
            if x >= 0.08 {
                return;
            }
            self.off = false;
            x / 0.08
        } else {
            roll()
        };
        self.exposures += 1;
        let incident = if outcome < 0.022 {
            self.facts = "Fatal electrical incident. The crew has secured the area.";
            Incident::Fatal
        } else if outcome < 0.04 {
            self.facts = "Worker injured. The site response team intervened.";
            Incident::Injury
        } else if outcome < 0.065 {
            self.facts = "The controller was damaged. Emergency parts billed.";
            Incident::Damage
        } else if outcome < 0.10 {
            self.facts = "Protection tripped. The station has lost power.";
            Incident::Trip
        } else {
            return;
        };
        if self.off {
            self.local_trip = true;
        } else {
            self.circuit = Circuit::Bay;
            self.off = true;
        }
        self.trips += 1;
        self.status = Status::Incident(incident);
    }
}
