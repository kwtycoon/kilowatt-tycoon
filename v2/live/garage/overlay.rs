//! A small work card, diegetic part targets and an incident/receipt surface.
use super::*;
use crate::live::control::ButtonFace;
use crate::live::inspect::{DIM, GOLD, INK, LINE, MINT, PAPER, TILE, WARNING};
use ButtonAction::*;
use bevy::ui::FocusPolicy;
use kilowatt_tycoon::ui::input::{Button, Interaction};
mod actions;
pub(super) mod cart;
mod quote;
use actions::BASE;
use kilowatt_tycoon::{
    components::{BelongsToSite, DriverState, FaultType},
    resources::{GameClock, GameState, MultiSiteManager},
};

#[derive(Component)]
pub(super) struct Readout;
#[derive(Component)]
pub(super) struct Clock;
#[derive(Component)]
pub(super) enum Live {
    Station,
    Lot,
    Load,
    Output,
    CircuitPreview,
    Impact,
    Payments,
    Cash,
    Voltage,
    ExitActivity,
    ExitCabinet,
    ExitSupply,
    ExitBarriers,
    Resume,
}
#[derive(Component)]
pub(super) struct BreakerPilot(Circuit);

impl BreakerPilot {
    fn visibility(&self, board: Board, readings: panel::Readings) -> Visibility {
        if readings.active(board, self.0) {
            Visibility::Inherited
        } else {
            Visibility::Hidden
        }
    }
}

#[derive(Component)]
pub(super) struct Progress;
#[derive(Component)]
pub(super) struct Marker(usize);
#[derive(Component)]
pub(super) struct Stem;

pub(super) fn root(commands: &mut Commands) -> Entity {
    commands
        .spawn((
            OnSite,
            Name::new("Garage · on-site service"),
            GlobalZIndex(12000),
            Node {
                position_type: PositionType::Absolute,
                width: percent(100.),
                height: percent(100.),
                ..default()
            },
            Interaction::None,
            FocusPolicy::Block,
        ))
        .id()
}

type OtherHud = (With<Node>, Without<ChildOf>, Without<OnSite>);

/// Game HUD roots must not obscure the work surface. Keep their entities
/// and previous visibility so closing the job costs no rebuild.
pub(super) fn isolate(
    garage: Res<Garage>,
    mut views: Query<(Entity, &mut Visibility), OtherHud>,
    mut restore: Local<std::collections::HashMap<Entity, Visibility>>,
) {
    if garage.active.is_some() {
        for (id, mut v) in &mut views {
            if *v != Visibility::Hidden {
                restore.entry(id).or_insert(*v);
                *v = Visibility::Hidden;
            }
        }
    } else if !restore.is_empty() {
        for (id, vis) in restore.drain() {
            if let Ok((_, mut v)) = views.get_mut(id)
                && *v == Visibility::Hidden
            {
                *v = vis;
            }
        }
    }
}

fn compact(window: &Window, _scale: f32) -> bool {
    window.width() < 840. && window.height() > window.width()
}
fn card_width(w: &Window, scale: f32) -> f32 {
    (w.width() / scale * 0.31).clamp(305., 360.)
}
fn reserve(s: &Session) -> f32 {
    if s.cable_brief() {
        12.
    } else if s.work().location == Location::Panel && s.breakers.len() > 8 && !s.wide {
        212.
    } else {
        BASE
    }
}
// Leave the same space for every quote page so the camera stays still
// while browsing. A short phone keeps the regular scrollable work card.
fn scene_percent(s: &Session, height: f32) -> f32 {
    if s.cable_brief() {
        (100. * (1. - 382. / height)).clamp(44., 56.)
    } else {
        44.
    }
}

pub(super) fn canvas(w: &Window, scale: f32, s: &Session) -> Rect {
    let (width, height) = (w.width(), w.height());
    if compact(w, scale) {
        let top = if s.work().location == Location::Panel {
            64.
        } else {
            40.
        };
        Rect::new(
            0.,
            top * scale,
            width,
            height * scene_percent(s, height / scale) / 100.,
        )
    } else {
        Rect::new(
            0.,
            24. * scale,
            width - card_width(w, scale) * scale - 16. * scale,
            height - reserve(s) * scale,
        )
    }
}
pub(super) fn in_scene(i: &Input, p: Vec2, s: &Session) -> bool {
    canvas(&i.window, i.scale.0, s).contains(p)
}
fn col(gap: f32) -> Node {
    Node {
        flex_direction: FlexDirection::Column,
        row_gap: px(gap),
        flex_shrink: 0.,
        ..default()
    }
}
fn row(gap: f32) -> Node {
    Node {
        width: percent(100.),
        align_items: AlignItems::Center,
        column_gap: px(gap),
        flex_shrink: 0.,
        ..default()
    }
}
fn spaced() -> Node {
    Node {
        justify_content: JustifyContent::SpaceBetween,
        ..row(6.)
    }
}
fn readout_row() -> impl Bundle {
    (
        Node {
            padding: UiRect::vertical(px(7.)),
            border: UiRect::bottom(px(1.)),
            ..spaced()
        },
        BorderColor::all(LINE),
        Pickable::IGNORE,
    )
}
fn shadow() -> BoxShadow {
    BoxShadow::new(
        Color::BLACK.with_alpha(0.26),
        px(0.),
        px(5.),
        px(1.),
        px(17.),
    )
}
fn badge() -> impl Bundle {
    (
        BackgroundColor(INK.with_alpha(0.955)),
        BorderColor::all(LINE),
        shadow(),
    )
}
struct Style<'a> {
    font: Handle<Font>,
    assets: &'a AssetServer,
}
impl Style<'_> {
    fn label(&self, value: impl Into<String>, size: f32, color: Color) -> impl Bundle {
        (
            Text::new(value),
            TextFont {
                font: self.font.clone().into(),
                font_size: FontSize::Px(size),
                ..default()
            },
            TextColor(color),
            Pickable::IGNORE,
        )
    }
    fn icon(&self, name: &str, size: f32, color: Color) -> impl Bundle {
        (
            ImageNode {
                color,
                ..ImageNode::new(self.assets.load(format!("kw://v2/art/icons/{name}.png")))
            },
            Node {
                width: px(size),
                height: px(size),
                flex_shrink: 0.,
                ..default()
            },
            Pickable::IGNORE,
        )
    }
    fn shortcut(&self, row: &mut ChildSpawnerCommands, value: &str, ink: Color) {
        row.spawn((
            Node {
                min_width: px(21.),
                height: px(21.),
                padding: UiRect::horizontal(px(4.)),
                border_radius: BorderRadius::all(px(5.)),
                border: UiRect::all(px(1.)),
                align_items: AlignItems::Center,
                justify_content: JustifyContent::Center,
                flex_shrink: 0.,
                ..default()
            },
            BorderColor::all(ink.with_alpha(0.55)),
            Pickable::IGNORE,
        ))
        .with_child(self.label(value.to_owned(), 12., ink));
    }
    fn action(
        &self,
        p: &mut ChildSpawnerCommands,
        s: &Session,
        a: ButtonAction,
        kind: usize,
        small: bool,
    ) {
        if matches!(a, Hero | Hire)
            && let Some(call) = s.estimate
        {
            quote::role(p, self, s, a, call, small);
            return;
        }
        let danger = matches!(a, Do(Action::ContinueLive) | SendAway(_));
        // Keep the normal shortcut. This is a consequence of the player's
        // choice, not one of the confirmation dialogs that is bound to Y.
        let outage = a == Do(Action::Switch) && !s.work().off && s.readings.at_risk > 0;
        let badge = if a == PutDown
            || (s.briefing && a == Exit)
            || (a == Resume && s.leave_prompt && kind != 0)
        {
            "Esc".to_string()
        } else if danger {
            "Y".to_string()
        } else if kind == 0 {
            "Enter".to_string()
        } else {
            kind.to_string()
        };
        let leave = !s.briefing
            && !s.work().complete()
            && (matches!(a, PackAndLeave | Exit) || a == Pack && s.leave_prompt && !s.packing());
        let face = if a == AfterVisit || leave {
            ButtonFace::SELECTED
        } else if danger {
            ButtonFace::DANGER
        } else if kind == 0 {
            ButtonFace::PRIMARY
        } else {
            ButtonFace::STANDARD
        };
        let text = if (kind == 0 && !outage) || a == AfterVisit || leave {
            INK
        } else {
            PAPER
        };
        let label = s.label(a);
        let height = if small { 39. } else { 48. };
        p.spawn((
            Button,
            a,
            face,
            Name::new(label.clone()),
            Node {
                border_radius: BorderRadius::all(px(8.)),
                border: ButtonFace::border(),
                height: px(height),
                padding: UiRect::horizontal(px(if small { 7. } else { 11. })),
                ..spaced()
            },
            face.paint(Interaction::None),
        ))
        .with_children(|r| {
            let size = if !small {
                17.
            } else if label.chars().count() > 16 {
                13.5
            } else {
                15.
            };
            r.spawn(self.label(label, size, text));
            self.shortcut(r, &badge, text);
        });
    }
    fn small(
        &self,
        p: &mut ChildSpawnerCommands,
        label: &str,
        action: ButtonAction,
        selected: bool,
    ) {
        let face = if selected {
            ButtonFace::SELECTED
        } else {
            ButtonFace::STANDARD
        };
        let caption = match action {
            PartsAndCosts | CustomizeCable => format!("{label}   ›"),
            BackToQuote => format!("‹   {label}"),
            _ => label.to_owned(),
        };
        p.spawn((
            Button,
            Name::new(label.split_whitespace().collect::<Vec<_>>().join(" ")),
            action,
            face,
            Node {
                border_radius: BorderRadius::all(px(7.)),
                border: ButtonFace::border(),
                height: px(
                    if matches!(action, PartsAndCosts | CustomizeCable | BackToQuote) {
                        37.
                    } else {
                        32.
                    },
                ),
                flex_grow: 1.,
                padding: UiRect::horizontal(px(7.)),
                align_items: AlignItems::Center,
                justify_content: JustifyContent::Center,
                ..default()
            },
            face.paint(Interaction::None),
        ))
        .with_child(self.label(caption, 13., if selected { INK } else { PAPER }));
    }
    fn leave_button(&self, parent: &mut ChildSpawnerCommands, compact: bool, shortcut: bool) {
        let face = ButtonFace::SERVICE;
        parent
            .spawn((
                Button,
                Name::new("Leave repair"),
                Leave,
                face,
                Node {
                    border_radius: BorderRadius::all(px(8.)),
                    height: px(38.),
                    padding: UiRect::horizontal(px(if compact { 6. } else { 11. })),
                    align_items: AlignItems::Center,
                    column_gap: px(if compact { 3. } else { 8. }),
                    border: ButtonFace::border(),
                    ..default()
                },
                face.paint(Interaction::None),
            ))
            .with_children(|r| {
                r.spawn((
                    self.icon("arrow", if compact { 14. } else { 18. }, MINT),
                    UiTransform::from_rotation(Rot2::PI),
                ));
                r.spawn(self.label(
                    if compact { "Leave" } else { "Leave repair" },
                    if compact { 14. } else { 16. },
                    PAPER,
                ));
                if shortcut {
                    r.spawn(self.label("Esc", 13., MINT));
                }
            });
    }
    fn metric(&self, p: &mut ChildSpawnerCommands, name: &str, value: String, color: Color) {
        p.spawn(spaced()).with_children(|r| {
            r.spawn(self.label(name, 13., DIM));
            r.spawn(self.label(value, 14., color));
        });
    }
}

impl Session {
    fn title(&self) -> (&'static str, &'static str, Color) {
        let w = self.work();
        if self.fatal() {
            return ("Fatal incident", "alert", WARNING);
        }
        if w.status == Status::Cancelled {
            return ("Job closed", "check", GOLD);
        }
        if w.complete() && self.order.was_disabled() {
            return ("Repaired · disabled", "check", GOLD);
        }
        if w.complete() {
            return ("Back in service", "check", MINT);
        }
        if self.paused {
            if self.leave_prompt {
                return ("Leave repair?", "wrench", GOLD);
            }
            return ("Repair paused", "pause", PAPER);
        }
        if self.leaving() {
            return ("Returning to station", "clock", MINT);
        }
        if let Some(h) = &self.delivery.run {
            return (h.label(), "wrench", MINT);
        }
        if self.placing() {
            return ("Parts cart", "wrench", GOLD);
        }
        if self.empty_at_bay() {
            return ("Cable bin empty", "warning", GOLD);
        }
        if let Some(t) = self.tool {
            return if t.align() {
                ("Align cassette", "plug", GOLD)
            } else {
                ("Set tension", "wrench", GOLD)
            };
        }
        if self.briefing {
            match self.occupancy {
                BayStatus::Occupied(..) => return ("Bay occupied", "warning", GOLD),
                BayStatus::Clearing => return ("Clearing bay", "clock", MINT),
                BayStatus::Free => {}
            }
            if w.power.task == ServiceTask::Filter {
                return (
                    "Air filter",
                    "wrench",
                    if w.power.rack.filter_due() {
                        GOLD
                    } else {
                        MINT
                    },
                );
            }
            if w.power.task == ServiceTask::Power {
                return ("Power service", "zap", MINT);
            }
            return match w.quote.fault {
                Some(FaultType::CableTheft) => ("Stolen cable", "warning", WARNING),
                Some(_) if self.cut => ("Cut cable", "warning", WARNING),
                Some(_) => ("Damaged cable", "warning", WARNING),
                None => {
                    let state = quote::condition(self, w.head);
                    if state.severity == crate::live::connector_status::Severity::Normal {
                        ("Cable service", "wrench", MINT)
                    } else {
                        (state.label, "warning", state.color())
                    }
                }
            };
        }
        if self.travelling() {
            return ("On the way", "pin", MINT);
        }
        if self.wide {
            return ("Station overview", "sites", PAPER);
        }
        if self.packing() && w.status == Status::Working {
            return if w.exit_step().is_some() {
                ("Ready to leave", "check", MINT)
            } else {
                ("Pack up to leave", "wrench", GOLD)
            };
        }
        if self.locating() {
            return ("Find the panel", "pin", GOLD);
        }
        match w.status {
            Status::Warning => return ("Fatal risk", "alert", WARNING),
            Status::Incident(Incident::Damage) => return ("Equipment damage", "alert", WARNING),
            Status::Incident(Incident::Injury) => return ("Worker injured", "alert", WARNING),
            Status::Incident(_) => return ("Protection tripped", "alert", WARNING),
            _ => {}
        }
        if w.recovery {
            return ("Owner release", "lock", GOLD);
        }
        if let Some(meter) = w.measuring() {
            return if meter.detected() {
                ("Voltage detected", "warning", WARNING)
            } else {
                ("Voltage test", "detect", GOLD)
            };
        }
        if w.recheck {
            return ("Recheck at bay", "zap", GOLD);
        }
        if self.rear_view() {
            return (
                match self.detail {
                    Some(cabinet::Part::Inlet) => "Incoming supply",
                    Some(cabinet::Part::Output) => match self.model {
                        4 => "Liquid cooling",
                        5 => "Media and output",
                        _ => "Output contactors",
                    },
                    _ if w.power.guard_up => "Module switches",
                    _ => "Rear power bay",
                },
                "zap",
                MINT,
            );
        }
        if self.cooling_open() {
            return (
                if w.power.filter_out {
                    "Intake filter"
                } else {
                    "Cooling assembly"
                },
                "eye",
                MINT,
            );
        }
        if self.rack_open() {
            return ("Power rack", "zap", MINT);
        }
        if let Some(p) = self.detail {
            return (
                match p {
                    cabinet::Part::Fan => "Cooling assembly",
                    cabinet::Part::Rack => "Power rack",
                    _ => "Control shelf",
                },
                "eye",
                MINT,
            );
        }
        if w.location == Location::Panel {
            return ("Power panel", "zap", GOLD);
        }
        if w.shield_out {
            return (
                if w.head == 0 { "Cable A" } else { "Cable B" },
                "plug",
                MINT,
            );
        }
        if w.door {
            return ("Inside the cabinet", "layers", MINT);
        }
        if w.tested() {
            return ("Prove the repair", "check", MINT);
        }
        if matches!(w.test, Test::Failed(_)) {
            return ("Test failed", "warning", WARNING);
        }
        if w.serviced() {
            return if w.off {
                ("Cabinet latched", "lock", MINT)
            } else {
                ("Test the charger", "zap", GOLD)
            };
        }
        if w.tag && !w.verified {
            return if w.last == Some(Action::Check) && w.remaining <= 0. {
                ("Wrong breaker", "warning", WARNING)
            } else {
                ("Charger test", "detect", GOLD)
            };
        }
        if w.verified {
            return ("Isolated", "lock", MINT);
        }
        ("Prepare the bay", "shield", PAPER)
    }
    fn controller_description(&self) -> &'static str {
        match self.model {
            2 => "The controller shares power between two drawers and monitors both cables.",
            3 => "The controller balances three power drawers across two cable outlets.",
            4 => {
                "The controller monitors the cooling loop and shares the rack between two high-power cables."
            }
            5 => "The media controller drives the display. All three drawers feed one cable.",
            crate::live::charger::MCS => {
                "The controller monitors liquid cooling and feeds the megawatt cable."
            }
            _ => "The harness links the display and reader to the controller.",
        }
    }

    fn guidance(&self) -> String {
        let w = self.work();
        if self.fatal() {
            return format!(
                "{} died during service at bay {:02}. The shift has ended. {}",
                self.name(),
                self.number,
                if self.retry {
                    "Your previous save is intact."
                } else {
                    "This job cannot be resumed."
                }
            );
        }
        if self.paused || self.leaving() {
            return self.exit_message();
        }
        if let Some(t) = self.tool {
            return if t.align() {
                "Drag the cassette sideways or use the arrows. Line up the marks before pressing it home."
            }else{
                "Hold to tighten. Release in the green band. Short taps turn one notch at a time."
            }.into();
        }
        if let Some((message, _)) = self.note {
            return message.into();
        }
        if let Some(h) = &self.delivery.run {
            return if h.loading() {
                "One of everything. This time, for sure.".into()
            } else if h.fetching() {
                format!("{} is walking to the cart.", self.name())
            } else if h.to.address == kilowatt_tycoon::resources::CartStop::Locker {
                if h.progress() < 0.48 {
                    "The spare was right where we left it. At the locker.".into()
                } else {
                    "Good thing this thing has wheels.".into()
                }
            } else if self.delivery.parked.address == kilowatt_tycoon::resources::CartStop::Locker {
                format!("All four bins full. Back to bay {:02}.", self.number)
            } else {
                format!(
                    "{} is wheeling the cart to bay {:02}.",
                    self.name(),
                    self.number
                )
            };
        }
        if self.placing() {
            return if self.short_cable() {
                "No cable on board. Restock at the locker before heading to the bay.".into()
            } else {
                format!(
                    "Drag the cart to bay {:02} or tap the bay to send {}.",
                    self.number,
                    self.name()
                )
            };
        }
        if self.empty_at_bay() {
            return format!(
                "Made it to bay {:02}. The cable didn’t. Bring the cart back to the locker.",
                self.number
            );
        }
        if self.short_cable()
            && !self.briefing
            && !self.packing()
            && !self.travelling()
            && w.status == Status::Working
            && w.location == Location::Bay
            && w.remaining <= 0.
            && !w.recheck
        {
            return self
                .shortage(kilowatt_tycoon::resources::Spare::Cable)
                .into();
        }
        if self.briefing {
            use kilowatt_tycoon::components::DriverState;
            match self.occupancy {
                BayStatus::Occupied(..) if self.can_defer => return "Service after visit lets this driver finish and pay. You can run the station while you wait.".into(),
                BayStatus::Occupied(_, DriverState::Charging) => return "Wait for the charge to finish, or end it now. The driver pays for energy already delivered.".into(),
                BayStatus::Occupied(_, DriverState::Arriving) => return "A driver is on the way. Let them finish their visit or turn them away before they park.".into(),
                BayStatus::Occupied(..) => return "Wait for the driver to leave or send them away to start work sooner.".into(),
                BayStatus::Clearing => return "Work can start once the lead is stowed and the vehicle pulls clear.".into(),
                BayStatus::Free => {}
            }
            if w.power.task == ServiceTask::Filter {
                let rack = w.power.rack;
                if rack.filter.dirtiest().is_some() && rack.filter.embedded >= 0.005 {
                    return format!(
                        "Cleaning is free. Only a new filter clears the {:.0}% embedded dust.",
                        rack.filter.embedded * 100.
                    );
                }
                return if rack.filter.dirtiest().is_some() {
                    "Knock dust off or sweep the filter for free. The element is reusable."
                } else if rack.filter.embedded > 0. {
                    "Only embedded dirt remains. Inspect for free or fit a new filter."
                } else {
                    "The filter is clear. Inspect it for free or choose another job."
                }
                .into();
            }
            if w.power.task == ServiceTask::Power {
                return "Check the drawers feeding this bay. A reset is free. Replacing a module costs extra.".into();
            }
            if w.quote.fault.is_some() && w.power.rack.degraded(w.power.spec.count) {
                return format!(
                    "Replace cable {} to reopen the bay. Restoring full rack power is optional.",
                    HEAD[w.quote.target]
                );
            }
            if w.quote.fault.is_some() && w.head != w.quote.target {
                return format!(
                    "{} is the spare. Only replacing cable {} will clear this ticket.",
                    HEAD[w.head], HEAD[w.quote.target]
                );
            }
            return if w.quote.fault.is_some() {
                if w.count > 1 {
                    format!(
                        "Replace cable {}. Match the serial on the faulty cassette before fitting a new one.",
                        HEAD[w.quote.target]
                    )
                } else {
                    "Replace the damaged cable. Look for the cassette below the controller.".into()
                }
            } else {
                "Replace a cable or improve its support. Choose your finish and which head to work on.".into()
            };
        }
        if w.status == Status::Warning {
            return format!(
                "{} could die opening this cabinet. Back out to test isolation at the charger, or deliberately accept the risk.",
                self.name()
            );
        }
        if self.incident() {
            return w.facts.into();
        }
        if w.recovery && !w.complete() && w.remaining <= 0. {
            return "Ticket changed. Secure the work area and release the original lock. The new job stays open.".into();
        }
        if let Some(meter) = w.measuring() {
            use voltage::{Mode, Stage::*};
            return match meter.stage() {
                TryStart => "Trying the start control. The charger must stay idle.".into(),
                Discharge => "Restart blocked. Waiting for the DC bus to discharge.".into(),
                OpenHatch => "Opening the rear hatch. The terminal guard stays in place.".into(),
                CloseHatch if meter.live => {
                    "Voltage present. Closing the hatch and keeping the lock on.".into()
                }
                CloseHatch => "Leads clear. Latching the rear hatch.".into(),
                Prove(mode) => format!(
                    "Checking the meter on the known 240 V {} source.",
                    mode.label()
                ),
                Measure(..) if meter.live && meter.contact() => {
                    "Stop. The locked breaker feeds a different bay.".into()
                }
                Measure(Mode::Ac, ..) => {
                    "Testing the incoming supply and each conductor to earth.".into()
                }
                Measure(Mode::Dc, ..) => {
                    "Testing the DC bus across both poles and to earth.".into()
                }
                Reprove(mode) => {
                    format!("Rechecking the meter on the 240 V {} source.", mode.label())
                }
                Withdraw if meter.live => "Voltage detected. Keep the service door closed.".into(),
                Withdraw => "Removing the test leads.".into(),
            };
        }
        if w.recheck {
            return "Shift change. The lock stays on. Repeat the check at the charger before touching any parts.".into();
        }
        if self.packing() && !self.wide && !self.travelling() && w.remaining <= 0. {
            return self.exit_message();
        }
        if self.travelling() && self.route_to.is_some() && self.path.is_empty() {
            return "Waiting for a clear path. Travel resumes automatically.".into();
        }
        if self.travelling() {
            return format!(
                "{} is heading to {}. Service actions become available on arrival.",
                self.name(),
                if w.walking == Some(Location::Panel) {
                    "the supply panel"
                } else {
                    "the bay"
                }
            );
        }
        if self.wide {
            return format!(
                "The lot runs in real time. Return to the job to continue work on bay {:02}.",
                self.number
            );
        }
        // A drawer keeps the rack close-up throughout its animation.
        // Describe the move in progress before showing inspection hints.
        if w.remaining > 0.
            && let Some(a) = w.last
        {
            return match a {
                Action::LoadTest if w.pulse.is_some() => {
                    "Drawing from site power. Customers keep priority.".into()
                }
                Action::LoadTest => "Bench check. The site is closed.".into(),
                Action::Startup => "Checking controls, latch and cassette seating.".into(),
                Action::ContinueLive => "Opening the service door with unverified power.".into(),
                _ => format!("{}…", self.label_for(Do(a), &self.before)),
            };
        }
        if self.rear_view() {
            if w.powered() {
                return "Power is live. Handling the rear equipment risks a fatal incident.".into();
            }
            if self.packing() {
                return if w.power.guard_up {
                    "Lower the module guard."
                } else {
                    "Latch the rear door and return to the front."
                }
                .into();
            }
            return match self.detail {
                Some(cabinet::Part::Rear)=>"The rear hatch opens onto the supply, module switches and outputs.",
                Some(cabinet::Part::Inlet)=>"The incoming contactor follows this bay’s breaker. The smaller fuses serve the auxiliary circuits.",
                Some(cabinet::Part::Output)=>match self.model {
                    4=>"Two liquid-cooled leads share the pump. The intake fans move air through the radiator.",
                    5=>"One contactor feeds cable A. The display controller occupies the second output position.",
                    3=>"The copper links connect two contactors to a shared three-module rack.",
                    _=>"Two contactors route power from the compact rack to cables A and B.",
                },
                _ if w.power.guard_up=>"Each switch controls the matching drawer. Standby removes its share of the rack. Resetting a trip leaves wear in place.",
                _=>"Lift the guard to operate the module switches. Close the rear door to return to the drawers."
            }.into();
        }
        if self.cooling_open() {
            return if w.powered() {
                "Power is still on. Moving the tray risks a fatal incident."
            } else if self.packing() && w.power.filter_out {
                "Slide the filter back into the cabinet to pack up."
            } else if w.power.filter_out && w.power.rack.filter.dirtiest().is_some() {
                "Tap a dark patch to knock off dust. Swipe right to brush all three sections for free."
            } else if w.power.filter_out && w.power.rack.filter.embedded>0. {
                "Only embedded dirt remains. Reuse the filter or buy a new one to clear it."
            } else if w.power.filter_out {
                "Intake clear. Slide the tray back in to reach the other parts."
            } else if w.power.rack.filter_due() {
                "Airflow is restricted. Pull out the filter to clear the intake."
            } else if self.model==4 {
                "The fans draw air through the radiator. Dust makes it harder to cool the liquid loop."
            } else {
                "Dust builds up as you deliver power. Reduced airflow makes the modules run hotter."
            }.into();
        }
        if self.rack_open() {
            if w.shield_out {
                return "The cable cover is on the cart. Refit it to access the rack.".into();
            }
            if let Some(i) = w.power.drawer {
                let m = w.power.rack.modules[i];
                if self.guided {
                    return if m.tripped { "A reset costs nothing. A worn module still runs at reduced power." }
                        else if m.worn() { "Return it at reduced power or buy a fresh module. A reset cannot restore worn components." }
                        else if m.isolated { "The drawer is on standby. Enable it to recover its capacity." }
                        else { "The drawer is working. Slide it back into the rack." }.into();
                }
                return self.evidence();
            }
            if self.guided
                && let Some(i) = w.power.next_drawer()
            {
                return format!(
                    "Check P{} first. Compare the available kW on each drawer.",
                    i + 1
                );
            }
            return self.evidence();
        }
        if !w.door && !w.serviced() && w.tag && !self.packing() && !w.verified {
            if w.location == Location::Panel {
                return format!(
                    "Breaker tagged. Test isolation at charger {:02}.",
                    self.number
                );
            }
            if w.last == Some(Action::Check) {
                if !w.powered() {
                    return "A tripped device cannot secure this bay. Return to the panel to check the lock.".into();
                }
                return format!(
                    "Bay {:02} still reads {} V AC. Return to the panel and check the breaker.",
                    self.number,
                    self.electrical.breaker(w.board, Circuit::Bay).volts
                );
            }
            return format!(
                "Bay {:02} · Test at the guarded terminals inside the rear hatch.",
                self.number
            );
        }
        if self.deciding()
            || (self.guided
                && w.location == Location::Bay
                && (w.door || w.serviced())
                && !w.complete()
                && !w.tested()
                && self.detail.is_none()
                && !self.packing())
        {
            return self.evidence();
        }
        if self.locating() {
            return format!(
                "The work area is marked. Select the power panel for bay {:02}.",
                self.number
            );
        }
        if self.detail == Some(cabinet::Part::Controller) {
            return self.controller_description().into();
        }
        if w.door && w.shield_out && !self.packing() && w.slots[w.head].proud {
            return "The amber stripe is showing. Reseat the cassette or risk a failed startup."
                .into();
        }
        if w.location == Location::Panel && w.directory && !w.off && self.chosen {
            return self.selection_message();
        }
        if w.complete() && w.power.task != ServiceTask::Cable {
            if w.power.task == ServiceTask::Filter {
                return if w.power.rack.filter_due() {
                    "Airflow is still restricted. The bay can run with reduced cooling."
                } else if w.power.filter_replaced {
                    "Fresh filter installed. The bay is ready for its next driver."
                } else if w.power.filter_cleaned {
                    "Filter cleaned and reused. No filter charge."
                } else {
                    "Filter checked. No loose dust or parts charge."
                }
                .into();
            }
            return "Power service complete. The next customer uses the installed rack.".into();
        }
        if w.tested() && !w.complete() {
            return w.test_summary();
        }
        if w.complete() {
            return format!(
                "Cable {} has a new serial. {}",
                HEAD[w.quote.target],
                if w.exposures > 0 {
                    "Live exposure recorded."
                } else if w.skipped_check() {
                    "Isolation check skipped."
                } else {
                    "Isolation verified."
                }
            );
        }
        w.facts.into()
    }
}

/// Keep the work order separate from navigation. A full rack does not
/// clear a cut lead, and a guided player can see both outcomes independently.
fn ticket(p: &mut ChildSpawnerCommands, ui: &Style, s: &Session, compact: bool) {
    let w = s.work();
    let i = w.quote.target;
    let slot = w.slots[i];
    let size = if compact { 12. } else { 14. };
    p.spawn((
        Node {
            border_radius: BorderRadius::all(px(12.)),
            position_type: PositionType::Absolute,
            left: px(16.),
            top: px(68.),
            padding: UiRect::axes(px(11.), px(8.)),
            border: UiRect::all(px(1.)),
            width: auto(),
            ..row(9.)
        },
        badge(),
        Pickable::IGNORE,
    ))
    .with_children(|line| {
        if w.power.task == ServiceTask::Cable {
            let (part, color) = match slot.assembly {
                Assembly::Original if s.cut => ("Cut", WARNING),
                Assembly::Original if w.quote.fault.is_some() => ("Damaged", WARNING),
                Assembly::Original => ("Original", PAPER),
                Assembly::Empty => ("Empty", GOLD),
                Assembly::Replacement if slot.proud => ("Check fit", GOLD),
                Assembly::Replacement if slot.free || slot.loose => ("Loose", GOLD),
                Assembly::Replacement => ("Fitted", MINT),
            };
            line.spawn(ui.label(format!("Cable {}  ·  {part}", HEAD[i]), size, color));
        }
        if w.power.task == ServiceTask::Filter {
            let rack = w.power.rack;
            let color = if rack.filter_due() { GOLD } else { MINT };
            line.spawn(ui.label(
                format!("Airflow  {:.0}%", rack.airflow() * 100.),
                size,
                color,
            ));
        }
        if w.power.spec.count > 0 {
            let spec = w.power.spec;
            let color = if w.power.rack.degraded(spec.count) {
                GOLD
            } else {
                MINT
            };
            if w.power.task != ServiceTask::Power {
                line.spawn(ui.label("│", size, DIM));
            }
            line.spawn(ui.label(
                format!(
                    "Rack  {:.1}/{:.1} kW",
                    w.power.available_kw(),
                    spec.nominal_kw()
                ),
                size,
                color,
            ));
        }
    });
}

/// Label the moving parts the player can operate. Opening a drawer,
/// releasing a cable and closing a panel use the same controls as the card.
fn part_tags(p: &mut ChildSpawnerCommands, ui: &Style, s: &Session, compact: bool) {
    use Action::*;
    let w = s.work();
    if s.wide || s.travelling() {
        return;
    }
    let mut pin = |action, title: &str| {
        let a = Do(action);
        let face = ButtonFace::STANDARD;
        p.spawn((
            Callout,
            Name::new(format!("Part · {title}")),
            Button,
            a,
            face,
            FocusPolicy::Block,
            Visibility::Hidden,
            Node {
                border_radius: BorderRadius::all(px(7.)),
                position_type: PositionType::Absolute,
                padding: UiRect::axes(px(10.), px(7.)),
                border: ButtonFace::border(),
                ..default()
            },
            face.paint(Interaction::None),
            shadow(),
        ))
        .with_children(|tag| {
            tag.spawn(ui.label(title.to_string(), 14., PAPER));
            tag.spawn((
                Stem,
                Pickable::IGNORE,
                Node {
                    position_type: PositionType::Absolute,
                    ..default()
                },
                BackgroundColor(GOLD),
            ));
        });
    };
    if s.locating() {
        pin(Go(Location::Panel), "Go to panel");
        return;
    }
    if w.location == Location::Panel {
        if w.directory
            && ((w.lock && w.tag && !w.serviced() && !s.packing())
                || (!w.off && (w.serviced() || s.packing())))
        {
            pin(
                Directory,
                if compact {
                    "Close door"
                } else {
                    "Close panel door"
                },
            );
        }
        return;
    }
    if let Some(i) = w.power.drawer {
        pin(Drawer(i), &format!("Stow P{}", i + 1));
        return;
    }
    if s.detail.is_some() || s.packing() {
        return;
    }
    if !w.door {
        match s.primary() {
            Some(Do(Check)) => pin(Check, "Rear voltage test"),
            Some(Do(Action::Startup)) => pin(Action::Startup, "Run startup"),
            Some(Do(LoadTest)) => pin(LoadTest, "Run load test"),
            _ => (),
        }
        return;
    }
    if !w.shield_out {
        if w.serviced() {
            pin(Door, "Latch cabinet");
        } else if w.power.task == ServiceTask::Cable {
            pin(
                Shield,
                &format!("Cable {}  ·  Lift cover", HEAD[w.quote.target]),
            );
        }
        return;
    }
    let slot = w.slots[w.head];
    let lead = HEAD[w.head];
    // A secured head can still have an open or damaged twin. Keep the
    // callout on that cassette until the cover is ready to go back.
    if let Some(Do(Select(i))) = s.primary() {
        pin(Select(i), &format!("Select cable {}", HEAD[i]));
    } else if slot.assembly == Assembly::Empty {
        if w.head == w.quote.target || w.power.task != ServiceTask::Cable {
            pin(Fit, &s.label(Do(Fit)));
        } else {
            pin(Refit, &s.label(Do(Refit)));
        }
    } else if (slot.assembly == Assembly::Original
        && w.head == w.quote.target
        && w.power.task == ServiceTask::Cable)
        || slot.proud
    {
        if !slot.free {
            pin(Guide, "Unclip guide");
        }
        if !slot.loose {
            pin(Retainer, "Release retainer");
        }
        if slot.free && slot.loose {
            if slot.proud {
                pin(Seat, "Reseat cassette");
            } else {
                pin(Remove, &format!("Slide out {lead}"));
            }
        }
    } else {
        if slot.free {
            pin(Guide, "Clip cable");
        }
        if slot.loose {
            pin(Retainer, "Tighten retainer");
        }
        if !slot.free && !slot.loose {
            pin(Shield, "Refit cover");
        }
    }
}

// At this point the important facts are what prevents departure. A
// verified isolation is still an open breaker, even with the panel shut.
fn exit_status(p: &mut ChildSpawnerCommands, ui: &Style) {
    let items = [
        ("Cabinet", Live::ExitCabinet),
        ("Supply", Live::ExitSupply),
        ("Barriers", Live::ExitBarriers),
    ];
    p.spawn(readout_row()).with_children(|row| {
        for (part, field) in items {
            row.spawn(col(2.)).with_children(|cell| {
                cell.spawn(ui.label(part, 13., DIM));
                cell.spawn((field, ui.label("", 15., GOLD)));
            });
        }
    });
}

fn guidance_color(s: &Session) -> Color {
    let w = s.work();
    let warn_circuit = !s.paused
        && !s.packing()
        && w.location == Location::Panel
        && w.directory
        && !s.wide
        && !s.travelling()
        && (w.off || s.chosen)
        && (!w.feeds_ticket() || s.readings.at_risk > 0);
    if s.note.is_some()
        || warn_circuit
        || w.status == Status::Warning
        || s.fatal()
        || matches!(w.test, Test::Failed(_))
    {
        WARNING
    } else {
        DIM
    }
}

fn sheet(p: &mut ChildSpawnerCommands, ui: &Style, s: &Session, small: bool, portrait: bool) {
    let w = s.work();
    // A full four-strip board needs space for all of its actions without
    // scrolling. Keep the clock and live status beside the short preview.
    if s.cable_brief() {
        quote::decision(p, ui, s, small, portrait);
        return;
    }
    let directory = portrait && actions::choosing(s);
    let (title, icon, tint) = s.title();
    p.spawn(row(10.)).with_children(|r| {
        r.spawn(ui.icon(icon, 23., tint));
        r.spawn(ui.label(title, if small { 21. } else { 24. }, PAPER));
        if s.can_inspect_breaker() {
            let mut label = s.label(BreakerView);
            if !portrait {
                label.push_str("   Z");
            }
            ui.small(r, &label, BreakerView, s.breaker_close);
        }
    });
    if !s.briefing && !w.complete() && !s.incident() && (s.paused || s.packing()) {
        exit_status(p, ui);
    } else if !s.briefing
        && !s.placing()
        && !s.empty_at_bay()
        && s.delivery.run.is_none()
        && !w.complete()
        && !s.incident()
    {
        let (state, tint) = if let Some(meter) = w.measuring() {
            if meter.detected() {
                ("Power live", WARNING)
            } else {
                ("Checking…", GOLD)
            }
        } else if w.verified {
            ("Verified", MINT)
        } else if w.powered() {
            ("Power live", WARNING)
        } else {
            ("Unverified", GOLD)
        };
        p.spawn(readout_row()).with_children(|r| {
            r.spawn(ui.label(
                if w.suspended {
                    "Bookings off"
                } else {
                    "Listed"
                },
                13.,
                if w.suspended { MINT } else { DIM },
            ));
            r.spawn(ui.label(
                if w.barriers { "Barriers" } else { "Unmarked" },
                13.,
                if w.barriers { MINT } else { DIM },
            ));
            r.spawn(ui.label(state, 13., tint));
        });
    }
    // The printed nameplate remains readable on small screens. When the
    // worker walks back, identify the actual bay even after a wrong choice.
    let at_probe =
        w.location == Location::Bay && w.tag && (w.recheck || (!w.serviced() && !w.door));
    if (s.can_inspect_breaker() || at_probe) && !s.paused && !s.packing() && !s.travelling() {
        let device = s
            .electrical
            .breaker(w.board, if at_probe { Circuit::Bay } else { w.circuit });
        p.spawn(ui.label(format!("DP-01   ·   {}", device.label()), 13., PAPER));
    }
    if w.measuring().is_some() && !s.paused && !s.packing() {
        p.spawn((
            Live::Voltage,
            ui.label("", if small { 18. } else { 21. }, PAPER),
        ));
    }
    let color = guidance_color(s);
    let mut guidance = p.spawn(ui.label(s.guidance(), if small { 14. } else { 15. }, color));
    if actions::choosing(s) {
        guidance.insert(Live::CircuitPreview);
    }
    if portrait && !s.practice && !s.paused && !directory && w.status != Status::HandedBack {
        p.spawn((Live::Station, ui.label("", 14., MINT)));
    }
    if portrait && !s.briefing && !s.paused {
        p.spawn((Clock, ui.label("", 14., PAPER)));
    }
    if directory {
        actions::portrait_actions(p, ui, s, small);
        return;
    }
    if let Some(t) = s.tool
        && !s.paused
    {
        if portrait {
            instrument(p, ui, s, t, small);
            ui.action(p, s, Apply, 0, small);
            ui.action(p, s, PutDown, 1, small);
        } else if t.action == Action::Fit {
            ui.metric(p, "Parts on fit", format!("${:.0}", w.next_price()), GOLD);
        }
        return;
    }
    if s.leaving() || s.packing() && w.exit_step().is_some() {
        // The exit checklist replaces the normal inspection readouts.
    } else if s.briefing && !s.paused {
        cart::manifest(p, ui, s);
        quote::sheet(p, ui, s);
    } else if !s.paused && (s.placing() || s.empty_at_bay() || s.delivery.run.is_some()) {
        cart::manifest(p, ui, s);
    } else if s.wide && !s.paused && !s.incident() {
        for (title, field) in [
            ("Drivers", Live::Lot),
            ("Grid load", Live::Load),
            ("Payments during job", Live::Payments),
            ("Company cash", Live::Cash),
        ] {
            if s.practice && matches!(field, Live::Payments | Live::Cash) {
                continue;
            }
            p.spawn(spaced()).with_children(|row| {
                row.spawn(ui.label(title, 14., DIM));
                row.spawn((field, ui.label("", 14., PAPER)));
            });
        }
    } else if w.complete() && !s.fatal() {
        let t = w.quote.target;
        rack_card(p, ui, s, false);
        test_meter(p, ui, w);
        if w.slots[t].assembly == Assembly::Replacement {
            ui.metric(
                p,
                "Installed",
                format!("{:02}-{}-{:03}", s.number, HEAD[t], w.revision[t] + 2),
                PAPER,
            );
        }
        ui.metric(
            p,
            "Load test",
            if w.test == Test::Loaded && w.pulse.is_none() {
                "Bench only"
            } else if w.test == Test::Loaded {
                "Passed"
            } else {
                "Skipped"
            }
            .into(),
            if w.test == Test::Loaded { MINT } else { GOLD },
        );
        if w.power.task == ServiceTask::Cable {
            ui.metric(
                p,
                "Fit",
                if w.adjustments == 0 {
                    "First try".to_owned()
                } else {
                    if w.adjustments == 1 {
                        "1 correction".into()
                    } else {
                        format!("{} corrections", w.adjustments)
                    }
                },
                if w.adjustments == 0 { MINT } else { PAPER },
            );
        }
        if w.power.filter_cleaned {
            let outcome = if w.power.filter_replaced {
                "New element"
            } else {
                "Reused"
            };
            let rack = w.power.rack;
            let airflow = w.power.airflow_change();
            let color = if rack.filter_due() { GOLD } else { MINT };
            if portrait {
                ui.metric(
                    p,
                    "Filter",
                    format!("{outcome}  ·  {airflow} airflow"),
                    color,
                );
            } else {
                ui.metric(p, "Filter", outcome.into(), MINT);
                ui.metric(p, "Airflow", airflow, color);
            }
        }
        ui.metric(p, "Interruptions", w.interrupted.to_string(), PAPER);
        ui.metric(p, "Parts", format!("\u{24}{:.2}", w.parts), PAPER);
        if !w.tech
            && w.serviced()
            && let Some(quote) = s.estimate
        {
            ui.metric(
                p,
                "DIY labour",
                format!("$0  ·  ${:.2} saved", quote.labour()),
                MINT,
            );
        } else {
            ui.metric(p, "Labour", format!("${:.2}", w.labour()), PAPER);
        }
        if w.fees > 0. {
            ui.metric(p, "Callouts", format!("\u{24}{:.0}", w.fees), WARNING);
        }
        ui.metric(
            p,
            "Total paid",
            format!("\u{24}{:.2}", w.parts + w.labour() + w.fees),
            GOLD,
        );
        if !s.practice {
            p.spawn((Live::Resume, ui.label("", 14., MINT)));
        }
    } else if w.status == Status::Warning {
        ui.metric(p, "Worker", s.name().into(), PAPER);
        ui.metric(
            p,
            "Bay supply",
            if w.powered() { "Live" } else { "Unverified" }.into(),
            WARNING,
        );
    } else if s.fatal() {
        ui.metric(p, "Cause", "Live exposure".into(), WARNING);
        ui.metric(p, "Worker", s.name().into(), PAPER);
        ui.metric(p, "Isolation", "Not verified".into(), GOLD);
    } else if !s.paused
        && !s.travelling()
        && !s.wide
        && !s.incident()
        && s.rack_open()
        && !w.shield_out
    {
        rack_card(p, ui, s, true);
        if let Some(i) = w.power.drawer
            && s.guided
        {
            let m = w.power.rack.modules[i];
            ui.metric(
                p,
                "Condition",
                format!(
                    "{}% wear   ·   {}% heat",
                    (m.wear * 100.).round(),
                    (m.heat * 100.).round()
                ),
                PAPER,
            );
        }
    } else if !s.paused && !s.travelling() && !s.wide && !s.incident() && s.rear_view() {
        if w.power.guard_up {
            rack_card(p, ui, s, true);
        } else {
            ui.metric(
                p,
                "Cabinet",
                format!(
                    "{} kW   ·   {} {}",
                    w.power.spec.rated_kw,
                    w.count,
                    if w.count == 1 { "lead" } else { "leads" }
                ),
                PAPER,
            );
            ui.metric(
                p,
                "Supply",
                if w.powered() {
                    "Live".into()
                } else {
                    "Off".into()
                },
                if w.powered() { WARNING } else { MINT },
            );
            rack_card(p, ui, s, false);
        }
    } else if !s.paused && !s.travelling() && !s.wide && !s.incident() && s.cooling_open() {
        let rack = w.power.rack;
        let tint = if rack.filter_due() { GOLD } else { MINT };
        ui.metric(
            p,
            "Filter load",
            format!("{:.0}% dust", rack.filter.loading() * 100.),
            tint,
        );
        ui.metric(p, "Airflow", w.power.airflow_change(), tint);
        if w.power.filter_out {
            let f = rack.filter;
            p.spawn(row(6.)).with_children(|r| {
                for (i, side) in ["Left", "Center", "Right"].into_iter().enumerate() {
                    let clean = f.loose(i) <= 0.;
                    let actionable = !clean && w.remaining <= 0.;
                    let mut segment = r.spawn((
                        Node {
                            border_radius: BorderRadius::all(px(6.)),
                            border: ButtonFace::border(),
                            flex_basis: px(0.),
                            flex_grow: 1.,
                            min_width: px(0.),
                            padding: UiRect::axes(px(6.), px(5.)),
                            ..col(5.)
                        },
                        ButtonFace::Disabled.paint(Interaction::None),
                    ));
                    if actionable {
                        segment.insert((
                            Button,
                            ButtonFace::STANDARD,
                            ButtonFace::STANDARD.paint(Interaction::None),
                            Name::new(format!("Knock {}", side.to_lowercase())),
                            Do(Action::KnockFilter(i)),
                        ));
                    }
                    segment.with_children(|cell| {
                        cell.spawn(ui.label(
                            format!("{}  {:.0}%", side, f.zones[i] * 100.),
                            13.,
                            if clean { MINT } else { PAPER },
                        ));
                        cell.spawn((
                            Node {
                                width: percent(100.),
                                height: px(5.),
                                ..default()
                            },
                            BackgroundColor(if clean { TILE } else { INK }),
                            Pickable::IGNORE,
                        ))
                        .with_children(|track| {
                            track.spawn((
                                Pickable::IGNORE,
                                Node {
                                    width: percent((f.zones[i] * 100.) as f32),
                                    height: px(5.),
                                    ..default()
                                },
                                BackgroundColor(if clean { MINT } else { GOLD }),
                            ));
                        });
                    });
                }
            });
        }
        let peak = rack
            .modules
            .iter()
            .take(w.power.spec.count)
            .map(|m| m.heat)
            .fold(0.0_f32, f32::max);
        ui.metric(
            p,
            "Hottest module",
            format!("{:.0}% heat", 100. * peak),
            if peak > 0.8 { GOLD } else { PAPER },
        );
    } else if !s.paused
        && !s.travelling()
        && !s.wide
        && !s.incident()
        && s.detail == Some(cabinet::Part::Controller)
    {
        ui.metric(
            p,
            "Supply",
            if w.powered() {
                "Live".into()
            } else {
                "Off".into()
            },
            if w.powered() { WARNING } else { PAPER },
        );
        if w.power.spec.count > 0 {
            ui.metric(
                p,
                "Online modules",
                format!(
                    "{} of {}",
                    w.power.rack.online(w.power.spec.count),
                    w.power.spec.count
                ),
                PAPER,
            );
            rack_card(p, ui, s, false);
        }
    } else if !s.paused && !s.travelling() && !s.wide && !s.incident() && s.detail.is_none() {
        if w.location == Location::Bay && w.tested() {
            rack_card(p, ui, s, false);
            test_meter(p, ui, w);
        } else if w.door && !w.shield_out {
            rack_card(p, ui, s, false);
        }
        if w.location == Location::Panel && w.directory {
            p.spawn(spaced()).with_children(|r| {
                for (name, field) in [("Grid load", Live::Load), ("EV output", Live::Output)] {
                    r.spawn(col(2.)).with_children(|data| {
                        data.spawn(ui.label(name, 13., DIM));
                        data.spawn((field, ui.label("", 17., PAPER)));
                    });
                }
            });
            p.spawn(row(7.)).with_children(|r| {
                r.spawn((
                    Node {
                        border_radius: BorderRadius::MAX,
                        width: px(10.),
                        height: px(10.),
                        ..default()
                    },
                    BackgroundColor(GOLD),
                ));
                r.spawn(ui.label("Supply on", 14., PAPER));
                r.spawn((
                    Node {
                        border_radius: BorderRadius::MAX,
                        width: px(16.),
                        height: px(5.),
                        margin: UiRect::left(px(12.)),
                        ..default()
                    },
                    BackgroundColor(MINT),
                ));
                r.spawn(ui.label("Drawing power", 14., PAPER));
            });
            if w.interrupted > 0 {
                ui.metric(p, "Job interruptions", w.interrupted.to_string(), GOLD);
            }
            let lock = if w.lock && w.tag {
                if w.verified && w.remaining <= 0. {
                    "Locked and tagged"
                } else {
                    "Lock + tag fitted"
                }
            } else if w.lock {
                "Locked · no tag"
            } else {
                "No lock or tag"
            };
            ui.metric(
                p,
                "Protection",
                lock.into(),
                if w.lock && w.tag { MINT } else { GOLD },
            );
        } else if w.shield_out {
            let i = w.head;
            let slot = w.slots[i];
            let serial = w.revision[i].saturating_add(if slot.assembly == Assembly::Replacement {
                2
            } else {
                1
            });
            ui.metric(
                p,
                "Selected",
                if slot.assembly == Assembly::Empty {
                    format!("{}   ·   Empty", HEAD[i])
                } else {
                    format!("{:02}-{}-{serial:03}", s.number, HEAD[i])
                },
                PAPER,
            );
            p.spawn(spaced()).with_children(|r| {
                for (released, open, closed) in [
                    (slot.free, "Guide open", "Guide clipped"),
                    (slot.loose, "Retainer loose", "Retainer locked"),
                ] {
                    r.spawn(ui.label(
                        if released { open } else { closed },
                        13.,
                        if released { GOLD } else { MINT },
                    ));
                }
            });
        }
    }
    let running = w.remaining > 0. && !s.paused && !w.complete();
    if portrait && s.leaving() && !s.paused {
        p.spawn((Live::ExitActivity, ui.label("", 16., PAPER)));
    }
    if portrait && (running || s.travelling() || s.leaving() && !s.paused) {
        p.spawn((
            Node {
                border_radius: BorderRadius::all(px(3.)),
                height: px(5.),
                width: percent(100.),
                ..default()
            },
            BackgroundColor(TILE),
        ))
        .with_child((
            Progress,
            Node {
                border_radius: BorderRadius::all(px(3.)),
                height: percent(100.),
                width: percent(0.),
                ..default()
            },
            BackgroundColor(if w.measuring().is_some_and(|m| m.detected()) {
                WARNING
            } else {
                MINT
            }),
        ));
    }
    if (portrait && w.status != Status::HandedBack) || actions::modal(s) {
        actions::portrait_actions(p, ui, s, small);
    }
}

#[allow(clippy::too_many_arguments)]
pub(super) fn refresh(
    mut commands: Commands,
    garage: Res<Garage>,
    assets: Res<AssetServer>,
    window: Single<&Window>,
    scale: Res<UiScale>,
    mut prior: Local<String>,
    mut mounted: Local<Option<MountedHeader>>,
) {
    let Some(s) = garage.active.as_ref() else {
        prior.clear();
        *mounted = None;
        return;
    };
    let w = s.work();
    // Visits can start or finish between pointer down and UI focus. Refresh
    // their meters, pilots and warnings in place, keeping the keypad mounted.
    let choosing = actions::choosing(s);
    // Keep the same Stop button under the pointer across every cleanup
    // animation. Only the live fields and progress bar change during a walk.
    let key = if s.leaving() && !s.paused && w.status == Status::Working {
        format!(
            "leaving|{:?}|{:?}|{}",
            s.ui_root,
            window.physical_size(),
            scale.0
        )
    } else {
        format!(
            "{:?}|{}|{:?}|{:?}|{}|{:?}|{}|{}|{:?}|{:?}|{}|{}|{}",
            s.ui_root,
            w.ticket_step,
            (
                s.guided,
                (s.quote_page, w.head, w.finish, w.stock),
                s.pack,
                s.breaker_close,
                choosing.then_some((s.chosen, w.circuit)),
                s.primary(),
                s.briefing
                    .then_some((s.estimate, s.tech_available, s.affordable)),
                w.power.task,
                s.occupancy,
                w.pulse
                    .map(|p| ((p.peak_kw * 10.) as u32, (p.input_kwh * 10000.) as u32))
            ),
            (
                s.options(),
                w.power.rack.modules.map(|m| m.condition()),
                s.delivery.stock.full(),
                s.delivery.run.as_ref().map(|h| h.label())
            ),
            if choosing {
                String::new()
            } else {
                s.guidance()
            },
            window.physical_size(),
            scale.0,
            w.remaining > 0.,
            s.detail,
            w.status,
            s.paused,
            s.wide,
            s.travelling()
        )
    };
    if *prior == key {
        return;
    }
    *prior = key;
    let ui = Style {
        assets: &assets,
        font: assets.load("kw://v2/art/Lato-Bold.ttf"),
    };
    let compact = compact(&window, scale.0);
    let small = compact || window.height() / scale.0 < 690.;
    let width = card_width(&window, scale.0);
    let show = !s.paused && !s.incident() && !w.complete() && w.status != Status::Warning;
    let hints = s.can_guide() && w.remaining <= 0. && !s.travelling();
    let body = Header::new(s, compact, show).refresh(&mut commands, &ui, &mut mounted, hints);
    commands.entity(body).with_children(|root| {
        toolbar(root, &ui, s, compact, show, window.width() / scale.0);
        work_card(
            root,
            &ui,
            s,
            compact,
            small,
            width,
            window.height() / scale.0,
        );
        if !compact && !s.cable_brief() {
            actions::dock(root, &ui, s, window.width() / scale.0);
        }
        if show && !s.leaving() && !s.briefing && s.tool.is_none() && w.remaining <= 0. {
            targets(root, &ui, s, compact);
        }
    });
}

// A work animation can finish on the frame that receives a press. Keep
// Leave and sound mounted while the actions and guide availability change.
#[derive(PartialEq)]
struct Header {
    root: Entity,
    compact: bool,
    leave: bool,
    shortcut: bool,
    practice: bool,
    guided: bool,
    title: String,
}

pub(super) struct MountedHeader {
    header: Header,
    hints: Entity,
    body: Entity,
}

impl Header {
    fn new(s: &Session, compact: bool, show: bool) -> Self {
        let w = s.work();
        let title = if compact {
            format!("BAY {:02}", s.number)
        } else if w.power.task == ServiceTask::Filter {
            format!("BAY {:02}    /    FILTER", s.number)
        } else if w.power.task == ServiceTask::Power {
            format!("BAY {:02}    /    RACK", s.number)
        } else {
            format!("BAY {:02}   /   {}", s.number, HEAD[w.quote.target])
        };
        let leave = show && !s.briefing && !s.leaving();
        Self {
            root: s.ui_root,
            compact,
            leave,
            shortcut: leave
                && !compact
                && !s.wide
                && s.detail.is_none()
                && !s.breaker_close
                && s.tool.is_none(),
            practice: s.practice,
            guided: s.guided,
            title,
        }
    }

    fn refresh(
        self,
        commands: &mut Commands,
        ui: &Style,
        mounted: &mut Option<MountedHeader>,
        hints: bool,
    ) -> Entity {
        if mounted.as_ref().is_some_and(|m| m.header != self) {
            *mounted = None;
        }
        let view = mounted.get_or_insert_with(|| self.mount(commands, ui));
        commands.entity(view.hints).insert(Node {
            display: if hints { Display::Flex } else { Display::None },
            ..default()
        });
        commands.entity(view.body).despawn_children();
        view.body
    }

    fn mount(self, commands: &mut Commands, ui: &Style) -> MountedHeader {
        let compact = self.compact;
        commands.entity(self.root).despawn_children();
        let row = commands
            .spawn((
                ChildOf(self.root),
                Node {
                    border_radius: BorderRadius::all(px(12.)),
                    position_type: PositionType::Absolute,
                    left: px(if compact { 8. } else { 16. }),
                    top: px(14.),
                    padding: UiRect::axes(px(if compact { 5. } else { 10. }), px(4.)),
                    width: auto(),
                    height: px(48.),
                    align_items: AlignItems::Center,
                    border: UiRect::all(px(1.)),
                    column_gap: px(if compact { 6. } else { 11. }),
                    ..default()
                },
                badge(),
            ))
            .with_children(|r| {
                if self.leave {
                    ui.leave_button(r, compact, self.shortcut);
                } else if !compact {
                    r.spawn(ui.icon("wrench", 20., GOLD));
                }
                if !compact || !self.leave {
                    r.spawn(ui.label(if self.practice { "PRACTICE" } else { "GARAGE" }, 15., GOLD));
                }
                r.spawn(ui.label(&self.title, 14., PAPER));
                crate::live::deck::speaker(r, ui.assets);
            })
            .id();
        let hints = commands
            .spawn((ChildOf(row), Node::default()))
            .with_children(|r| {
                ui.small(
                    r,
                    match (self.guided, compact) {
                        (_, true) => "Hints",
                        (true, false) => "Hints on   G",
                        (false, false) => "Show hints   G",
                    },
                    Guidance,
                    self.guided,
                );
            })
            .id();
        let body = commands
            .spawn((
                ChildOf(self.root),
                Node {
                    position_type: PositionType::Absolute,
                    width: percent(100.),
                    height: percent(100.),
                    ..default()
                },
            ))
            .id();
        MountedHeader {
            header: self,
            hints,
            body,
        }
    }
}

fn toolbar(
    root: &mut ChildSpawnerCommands,
    ui: &Style,
    s: &Session,
    compact: bool,
    show: bool,
    view_width: f32,
) {
    let w = s.work();
    // On phones the raised guard sits just under the toolbar. The rear
    // inspection card already reports rack capacity, so leave the grip clear.
    let single_row = !s.wide && (w.location == Location::Panel || compact && s.behind());
    if show && !s.leaving() && !s.briefing && !single_row {
        ticket(root, ui, s, compact);
    }
    if compact && show && !s.briefing {
        if !s.leaving() && !s.travelling() && s.tool.is_none() && w.remaining <= 0. {
            root.spawn((
                Node {
                    border_radius: BorderRadius::all(px(12.)),
                    position_type: PositionType::Absolute,
                    top: px(if single_row { 14. } else { 67. }),
                    right: px(if single_row { 87. } else { 9. }),
                    height: px(40.),
                    align_items: AlignItems::Center,
                    padding: UiRect::horizontal(px(4.)),
                    ..default()
                },
                badge(),
            ))
            .with_children(|p| {
                ui.small(
                    p,
                    if s.wide { "Return" } else { "Lot view" },
                    if s.wide { Return } else { Overview },
                    false,
                )
            });
        }
        root.spawn((
            Node {
                border_radius: BorderRadius::all(px(12.)),
                position_type: PositionType::Absolute,
                top: px(12.),
                right: px(9.),
                height: px(44.),
                align_items: AlignItems::Center,
                padding: UiRect::horizontal(px(4.)),
                ..default()
            },
            badge(),
        ))
        .with_children(|p| ui.small(p, "Pause", Pause, false));
    }
    if !(compact || s.practice && s.cable_brief()) {
        let over_door = w.door && !s.wide && view_width >= 850.;
        root.spawn((
            Node {
                border_radius: BorderRadius::all(px(12.)),
                position_type: PositionType::Absolute,
                left: if over_door { auto() } else { px(16.) },
                right: if over_door { px(16.) } else { auto() },
                top: if over_door { px(14.) } else { auto() },
                bottom: if over_door {
                    auto()
                } else {
                    px(reserve(s) + 4.)
                },
                padding: UiRect::axes(px(13.), px(9.)),
                align_items: AlignItems::Center,
                column_gap: px(10.),
                border: UiRect::all(px(1.)),
                ..default()
            },
            badge(),
        ))
        .with_children(|r| {
            r.spawn(ui.icon("clock", 17., MINT));
            r.spawn(col(3.)).with_children(|stack| {
                if !s.practice {
                    stack.spawn((Live::Station, ui.label("", 14., MINT)));
                }
                if !s.cable_brief() {
                    stack.spawn((Clock, ui.label("", 14., PAPER)));
                }
            });
            if show && !s.briefing {
                if !s.leaving() && !s.travelling() && s.tool.is_none() && w.remaining <= 0. {
                    ui.small(
                        r,
                        if s.wide { "Return" } else { "Lot view" },
                        if s.wide { Return } else { Overview },
                        false,
                    );
                }
                ui.small(r, "Pause", Pause, false);
            }
        });
        if show && s.briefing && !s.cable_brief() && view_width > 1160. {
            root.spawn((
                Node {
                    border_radius: BorderRadius::all(px(7.)),
                    position_type: PositionType::Absolute,
                    left: px(16.),
                    top: px(68.),
                    padding: UiRect::axes(px(11.), px(6.)),
                    ..default()
                },
                BackgroundColor(INK.with_alpha(0.78)),
            ))
            .with_child(ui.label(
                "Click a part    ·    Drag to orbit    ·    Scroll to zoom    ·    F to reset",
                13.,
                PAPER,
            ));
        }
    }
}

fn work_card(
    root: &mut ChildSpawnerCommands,
    ui: &Style,
    s: &Session,
    compact: bool,
    small: bool,
    width: f32,
    height: f32,
) {
    let split = scene_percent(s, height);
    let center = actions::modal(s);
    let receipt = compact && s.work().status == Status::HandedBack && !center;
    if compact {
        root.spawn((
            Node {
                position_type: PositionType::Absolute,
                left: px(0.),
                right: px(0.),
                top: percent(split),
                bottom: px(0.),
                border: UiRect::top(px(1.)),
                ..default()
            },
            BackgroundColor(INK),
            BorderColor::all(LINE),
            Pickable::IGNORE,
        ));
    }
    // A receipt can grow when a filter, an extra callout or a correction
    // is billed. Keep the way back to the lot outside the scrolling totals.
    let mut bottom = if compact || center { 12. } else { reserve(s) };
    if receipt {
        root.spawn(Node {
            position_type: PositionType::Absolute,
            left: px(10.),
            right: px(10.),
            bottom: px(bottom),
            flex_direction: FlexDirection::Column,
            ..default()
        })
        .with_children(|p| ui.action(p, s, Exit, 0, false));
        bottom += 48. + 8.;
    }
    root.spawn((
        Node {
            position_type: PositionType::Absolute,
            left: if compact {
                px(10.)
            } else if center {
                percent(0.)
            } else {
                auto()
            },
            right: if compact {
                px(10.)
            } else if center {
                percent(0.)
            } else {
                px(18.)
            },
            top: if compact {
                percent(split + 1.)
            } else {
                px(12.)
            },
            bottom: px(bottom),
            width: if !compact && !center {
                px(width)
            } else {
                auto()
            },
            justify_content: JustifyContent::Center,
            align_items: AlignItems::Center,
            ..default()
        },
        if center && !compact {
            BackgroundColor(INK.with_alpha(0.55))
        } else {
            BackgroundColor(Color::NONE)
        },
    ))
    .with_children(|parent| {
        parent
            .spawn((
                Readout,
                ScrollPosition::default(),
                Node {
                    border_radius: BorderRadius::all(px(12.)),
                    width: if !compact && center {
                        px(395.)
                    } else {
                        percent(100.)
                    },
                    max_height: percent(100.),
                    overflow: Overflow::scroll_y(),
                    padding: UiRect::all(px(if small { 13. } else { 18. })),
                    border: UiRect::all(px(1.)),
                    ..col(if receipt {
                        4.
                    } else if small {
                        7.
                    } else {
                        11.
                    })
                },
                badge(),
                Interaction::None,
                FocusPolicy::Block,
            ))
            .with_children(|p| sheet(p, ui, s, small, compact));
    });
}

fn targets(root: &mut ChildSpawnerCommands, ui: &Style, s: &Session, compact: bool) {
    if s.empty_at_bay() || s.paused {
        return;
    }
    if s.placing() {
        cart::pins(root, ui, s);
        return;
    }
    part_tags(root, ui, s, compact);
    for i in 0..(s.work().board.switch_count() + 3).max(12) {
        root.spawn((
            Marker(i),
            Pickable::IGNORE,
            Visibility::Hidden,
            Node {
                border_radius: BorderRadius::MAX,
                position_type: PositionType::Absolute,
                width: px(20.),
                height: px(20.),
                border: UiRect::all(px(2.)),
                ..default()
            },
            BackgroundColor(INK.with_alpha(0.65)),
            BorderColor::all(PAPER),
            shadow(),
        ));
    }
    root.spawn((
        Callout,
        Pickable::IGNORE,
        Visibility::Hidden,
        Node {
            border_radius: BorderRadius::all(px(6.)),
            position_type: PositionType::Absolute,
            padding: UiRect::axes(px(10.), px(6.)),
            ..default()
        },
        BackgroundColor(INK.with_alpha(0.96)),
    ))
    .with_child(ui.label("", 14., GOLD));
}

/// Stay inside the work surface, with a line to the matching ring.
/// Cart spares sit side by side, so a label beside A could cover B.
/// Return the label's origin and the line relative to its inner border.
fn tag_position(
    bounds: Rect,
    part: Vec2,
    size: Vec2,
    vertical: bool,
    prefer_left: bool,
) -> Option<(Vec2, Rect)> {
    if !size.cmpgt(Vec2::ZERO).all() || size.cmpgt(bounds.size()).any() {
        return None;
    }
    let centered = (part - size * 0.5).clamp(bounds.min, bounds.max - size);
    let left = part.x - size.x - bounds.min.x;
    let right = bounds.max.x - size.x - part.x;
    let above = part.y - bounds.min.y - size.y;
    let below = bounds.max.y - part.y - size.y;
    let edge = 19.;
    let ring = 8.;
    if (vertical || left.max(right) < edge) && above.max(below) >= edge {
        let up = above >= edge;
        let gap = if up { above } else { below }.min(39.);
        let y = if up {
            part.y - gap - size.y
        } else {
            part.y + gap
        };
        let x = part.x - centered.x - 2.;
        let start = if up { size.y - 1. } else { ring - gap - 1. };
        let line = Rect::from_corners(vec2(x, start), vec2(x + 2., start + gap - ring));
        return Some((vec2(centered.x, y), line));
    }
    if left.max(right) < edge || !(bounds.min.y..=bounds.max.y).contains(&part.y) {
        return None;
    }
    let to_left = if prefer_left {
        left >= edge
    } else {
        right < edge
    };
    let gap = if to_left { left } else { right }.min(35.);
    let x = if to_left {
        part.x - gap - size.x
    } else {
        part.x + gap
    };
    let y = part.y - centered.y - 2.;
    let start = if to_left {
        size.x - 1.
    } else {
        ring - gap - 1.
    };
    let line = Rect::from_corners(vec2(start, y), vec2(start + gap - ring, y + 2.));
    Some((vec2(x, centered.y), line))
}

fn interruption(feeds_ticket: bool, at_risk: usize) -> (String, Color) {
    if !feeds_ticket {
        ("Work bay stays live".into(), WARNING)
    } else if at_risk > 0 {
        let who = if at_risk == 1 { "session" } else { "sessions" };
        (format!("Would stop {at_risk} {who}"), WARNING)
    } else {
        ("Tap the handle or pull down to switch off".into(), DIM)
    }
}

/// These values move with the live lot. Updating a text node must never
/// replace a button under a held finger or reset a gesture in progress.
pub(super) fn station(
    garage: Res<Garage>,
    sites: Res<MultiSiteManager>,
    (clock, build, game): (Res<GameClock>, Res<BuildState>, Res<GameState>),
    chargers: Query<(&Charger, &BelongsToSite)>,
    drivers: Query<(&Driver, &BelongsToSite)>,
    mut fields: Query<(&Live, &mut Text, &mut TextColor)>,
    mut pilots: Query<(&BreakerPilot, &mut Visibility)>,
) {
    let Some(s) = garage.active.as_ref() else {
        return;
    };
    let Some(site) = sites.get_site(s.order.site) else {
        return;
    };
    let charging = chargers
        .iter()
        .filter(|(c, b)| b.site_id == site.id && c.is_charging && !c.connectors.interrupted)
        .count();
    let open = build.is_open && !clock.day_ending;
    let w = s.work();
    for (pilot, mut visibility) in &mut pilots {
        visibility.set_if_neq(pilot.visibility(w.board, s.readings));
    }
    for (field, mut text, mut color) in &mut fields {
        let mut state = |pending: bool, blocked: &str, clear: &str| {
            color.set_if_neq(TextColor(if pending { GOLD } else { MINT }));
            if pending {
                blocked.to_owned()
            } else {
                clear.to_owned()
            }
        };
        let line = match field {
            Live::Voltage => {
                use voltage::Stage::*;
                let Some(meter) = w.measuring() else { continue };
                let device = s.electrical.breaker(w.board, Circuit::Bay);
                let target = match meter.stage() {
                    TryStart => "Start control".into(),
                    Discharge => "Stored energy".into(),
                    OpenHatch => "Rear access".into(),
                    CloseHatch => "Rear latch".into(),
                    Prove(_) | Reprove(_) => "Proving unit".into(),
                    Measure(_, a, b) => {
                        format!("{} / {}", a.label(device.poles), b.label(device.poles))
                    }
                    Withdraw => "Leads clear".into(),
                };
                let reading = meter.reading(device);
                color.set_if_neq(TextColor(if meter.detected() { WARNING } else { PAPER }));
                match reading {
                    Some((volts, mode)) => format!("{target}    ·    {volts} V {}", mode.label()),
                    None if meter.stage().sockets().is_some() => format!("{target}    ·    —"),
                    None => target,
                }
            }
            Live::ExitActivity => s.exit_activity(),
            Live::ExitCabinet => state(w.door, "Open", "Closed"),
            Live::ExitSupply => state(w.off, "Off", "On"),
            Live::ExitBarriers => state(w.barriers, "In place", "Clear"),
            Live::Station if clock.day_ending => {
                format!("Day {}   ·   Closing the station", clock.day)
            }
            Live::Station if !open => format!("Day {}   ·   Before opening", clock.day),
            Live::Station => format!(
                "Day {}   ·   {}   ·   {charging} charging",
                clock.day,
                clock.time_of_day_12h()
            ),
            Live::Lot => {
                // One driver can be in both AC and DC queues.
                let waiting = drivers
                    .iter()
                    .filter(|(d, b)| {
                        b.site_id == site.id
                            && matches!(
                                d.state,
                                DriverState::Queued | DriverState::WaitingForCharger
                            )
                    })
                    .count();
                format!("{charging} charging   ·   {waiting} waiting")
            }
            Live::CircuitPreview => {
                color.set_if_neq(TextColor(guidance_color(s)));
                s.guidance()
            }
            Live::Impact => {
                let (line, tint) = interruption(w.feeds_ticket(), s.readings.at_risk);
                color.set_if_neq(TextColor(tint));
                line
            }
            Live::Load => format!("{:.0} kVA", site.phase_loads.total_load()),
            Live::Output => format!("{:.0} kW", s.readings.output_kw),
            Live::Payments => format!(
                "${:.2}",
                (site.total_revenue - s.site_revenue_at_entry).max(0.)
            ),
            Live::Cash => crate::live::deck::money(game.cash),
            Live::Resume if s.order.was_disabled() => "Enable this bay to take bookings.".into(),
            Live::Resume if clock.day_ending => "Return to finish the day.".into(),
            Live::Resume if !open => "Ready for the next opening.".into(),
            Live::Resume if s.prior.paused => "The station will stay paused.".into(),
            Live::Resume => format!("Station resumes at {} speed.", s.prior.speed.display_name()),
        };
        if text.0 != line {
            text.0 = line;
        }
    }
}

#[allow(clippy::type_complexity, clippy::too_many_arguments)]
pub(super) fn paint(
    garage: Res<Garage>,
    scale: Res<UiScale>,
    window: Single<&Window>,
    mut text: Query<&mut Text>,
    times: Query<Entity, With<Clock>>,
    mut work: Query<&mut Node, (With<Progress>, Without<Marker>, Without<Callout>)>,
    mut markers: Query<(&Marker, &mut Node, &mut BorderColor, &mut Visibility), Without<Callout>>,
    mut callouts: Query<
        (
            &mut Node,
            &ComputedNode,
            &Children,
            &mut Visibility,
            Option<&ButtonAction>,
        ),
        With<Callout>,
    >,
    mut stems: Query<
        &mut Node,
        (
            With<Stem>,
            Without<Marker>,
            Without<Callout>,
            Without<Progress>,
        ),
    >,
    mut buttons: Query<
        (
            &Interaction,
            &ButtonFace,
            &mut BackgroundColor,
            &mut BorderColor,
            Option<&ButtonAction>,
        ),
        Without<Marker>,
    >,
) {
    let Some(s) = garage.active.as_ref() else {
        return;
    };
    let w = s.work();
    let time = w.elapsed as u32;
    for e in &times {
        if let Ok(mut t) = text.get_mut(e) {
            if s.briefing && !s.paused {
                let price = if w.power.task == ServiceTask::Cable {
                    s.estimate.map_or(w.next_price(), |q| q.parts)
                } else {
                    0.
                };
                t.0 = format!("DIY from   ·   ${price:.2}");
                continue;
            }
            t.0 = format!(
                "{}    {:02}:{:02}    ·    {}    ·    \u{24}{:.2}",
                if s.paused {
                    "Paused"
                } else if w.complete() {
                    "Total"
                } else {
                    "Real time"
                },
                time / 60,
                time % 60,
                s.name(),
                w.labour() + w.parts + w.fees
            );
        }
    }
    for mut n in &mut work {
        n.width = percent(
            100. * if let Some(run) = &s.delivery.run {
                run.progress()
            } else if s.travelling() {
                s.travel.progress(s.distance_left, s.route_length, w.tech)
            } else {
                w.progress()
            },
        );
    }
    for (interaction, face, mut bg, mut border, action) in &mut buttons {
        let face = if action == Some(&Do(Action::Switch)) && !w.off && s.readings.at_risk > 0 {
            ButtonFace::DANGER
        } else {
            *face
        };
        let (fill, edge) = face.paint(*interaction);
        bg.set_if_neq(fill);
        border.set_if_neq(edge);
    }
    let rect = canvas(&window, scale.0, s);
    let brush = s.drag.and_then(|d| d.brush_hint(scale.0, rect));
    // Keep the stroke cue above the work. Moving over the next pleat
    // during a swipe shouldn't offer another knock under the brush.
    let active = if brush.is_some() {
        s.drag.and_then(|d| d.target)
    } else {
        s.hot.or_else(|| {
            s.targets
                .iter()
                .copied()
                .find(|t| Some(t.action) == s.suggested_spot())
        })
    };
    let pinned = |a| callouts.iter().any(|(_, _, _, _, p)| p.copied() == Some(a));
    for (m, mut n, mut b, mut v) in &mut markers {
        let Some(t) = s.targets.get(m.0).filter(|_| brush.is_none()) else {
            *v = Visibility::Hidden;
            continue;
        };
        let selected = active == Some(*t);
        if !selected
            && matches!(
                t.point,
                Point::Directory(panel::Part::Switch(_) | panel::Part::Lock | panel::Part::Tag)
            )
        {
            // The physical labels and red handles are the targets. Extra
            // white dots would obscure the numbers on a dense board.
            *v = Visibility::Hidden;
            continue;
        }
        let r = if selected { 13. } else { 6.5 };
        n.left = px(t.pos.x / scale.0 - r);
        n.top = px(t.pos.y / scale.0 - r);
        n.width = px(r * 2.);
        n.height = px(r * 2.);
        *b = BorderColor::all(if selected || pinned(t.action) {
            GOLD
        } else {
            PAPER
        });
        *v = Visibility::Inherited;
    }
    let hover = active.filter(|t| !pinned(t.action));
    let limit = rect.max / scale.0;
    for (mut n, computed, children, mut v, pin) in &mut callouts {
        let target = match pin {
            Some(a) => s.targets.iter().find(|t| t.action == *a).copied(),
            None => hover,
        };
        let Some(t) = target else {
            *v = Visibility::Hidden;
            continue;
        };
        let Vec2 { x, y } = t.pos / scale.0;
        if pin.is_some() {
            let size = computed.size() * computed.inverse_scale_factor();
            let part = vec2(x, y);
            let bounds = Rect::new(5., 108., limit.x - 6., limit.y - 4.);
            // Keep the number and latch visible on narrow screens.
            let probe = matches!(t.action, Do(Action::Check));
            let above = matches!(t.action, Do(Action::Fit | Action::Refit))
                || probe && part.x - size.x - bounds.min.x < 19.;
            let Some((origin, line)) = tag_position(
                bounds,
                part,
                size,
                above,
                probe || (w.shield_out && w.head == 1),
            ) else {
                *v = Visibility::Hidden;
                continue;
            };
            n.left = px(origin.x);
            n.top = px(origin.y);
            if let Ok(mut stem) = stems.get_mut(children[1]) {
                stem.left = px(line.min.x);
                stem.top = px(line.min.y);
                stem.width = px(line.width());
                stem.height = px(line.height());
            }
            *v = Visibility::Inherited;
            continue;
        }
        if let Some(hint) = brush {
            let size = computed.size() * computed.inverse_scale_factor();
            n.left = px((rect.center().x / scale.0 - size.x * 0.5).max(4.));
            let top = t
                .plate
                .map_or(y, |q| q.iter().map(|v| v.y / scale.0).fold(y, f32::min));
            n.top = px((top - 40.).max(72.));
            if let Ok(mut text) = text.get_mut(children[0]) {
                text.0 = hint.into();
            }
            *v = Visibility::Inherited;
            continue;
        }
        let label = match t.action {
            Do(Action::KnockFilter(i)) => {
                let side = ["left", "center", "right"][i];
                if w.power.rack.filter.loose(i) > 0. {
                    format!("Knock {side}")
                } else {
                    "Cleared".to_string()
                }
            }
            Inspect(cabinet::Part::Fan) => "Cooling bank".to_string(),
            Inspect(cabinet::Part::Controller) => "Control shelf".to_string(),
            Inspect(cabinet::Part::Rack) => "Power rack".to_string(),
            other => s.label(other),
        };
        let len = label.chars().count() as f32 * 7.3 + 24.;
        n.left = px(if (limit.x - x) > len + 25. {
            x + 21.
        } else {
            (x - len - 16.).max(4.)
        });
        n.top = px((y - 14.).max(2.));
        if let Ok(mut text) = text.get_mut(children[0]) {
            text.0 = label;
        }
        *v = Visibility::Inherited;
    }
}

#[derive(Component)]
pub(super) struct Needle;
#[derive(Component)]
pub(super) struct Hint;

fn instrument(
    p: &mut ChildSpawnerCommands,
    ui: &Style,
    s: &Session,
    t: tool::Tool,
    portrait: bool,
) {
    let w = s.work();
    let (lo, hi) = t.band();
    p.spawn((
        Node {
            border_radius: BorderRadius::all(px(8.)),
            padding: UiRect::all(px(13.)),
            ..col(9.)
        },
        BackgroundColor(TILE),
    ))
    .with_children(|panel| {
        panel.spawn(spaced()).with_children(|row| {
            row.spawn(ui.label(format!("CABLE {}", HEAD[w.head]), 12., DIM));
            row.spawn((Hint, ui.label(t.feedback(), 14., GOLD)));
        });
        panel
            .spawn((
                Node {
                    border_radius: BorderRadius::all(px(4.)),
                    width: percent(100.),
                    height: px(25.),
                    margin: UiRect::vertical(px(4.)),
                    ..default()
                },
                BackgroundColor(INK),
            ))
            .with_children(|line| {
                let band = |a: f32, b: f32| Node {
                    position_type: PositionType::Absolute,
                    left: percent(100. * a),
                    width: percent(100. * (b - a)),
                    height: percent(100.),
                    ..default()
                };
                if !t.align() {
                    line.spawn((band(hi, 1.), BackgroundColor(WARNING.with_alpha(0.38))));
                }
                line.spawn((
                    Node {
                        border_radius: BorderRadius::all(px(3.)),
                        ..band(lo, hi)
                    },
                    BackgroundColor(MINT.with_alpha(0.57)),
                ));
                for i in 1..20 {
                    let n = if i % 5 == 0 { 14. } else { 6. };
                    line.spawn((
                        Node {
                            position_type: PositionType::Absolute,
                            left: percent(i as f32 * 5.),
                            bottom: px(0.),
                            height: px(n),
                            width: px(1.),
                            ..default()
                        },
                        BackgroundColor(PAPER.with_alpha(0.48)),
                    ));
                }
                line.spawn((
                    Needle,
                    Node {
                        border_radius: BorderRadius::all(px(3.)),
                        position_type: PositionType::Absolute,
                        left: percent(t.progress() * 98.),
                        top: px(-4.),
                        height: px(33.),
                        width: percent(2.),
                        ..default()
                    },
                    BackgroundColor(PAPER),
                    shadow(),
                ));
            });
        if t.align() {
            panel.spawn(row(6.)).with_children(|r| {
                ui.small(r, "Move left", Shift(-1), false);
                ui.small(r, "Move right", Shift(1), false);
            });
        }
    });
    if portrait && t.action == Action::Fit {
        ui.metric(
            p,
            "Parts on fit",
            format!("\u{24}{:.0}", w.next_price()),
            GOLD,
        );
    }
}

pub(super) fn needle(
    garage: Res<Garage>,
    mut pointer: Query<&mut Node, With<Needle>>,
    mut hints: Query<(&mut Text, &mut TextColor), With<Hint>>,
) {
    let Some(t) = garage.active.as_ref().and_then(|s| s.tool) else {
        return;
    };
    for mut n in &mut pointer {
        n.left = percent(t.progress() * 98.);
    }
    for (mut value, mut tint) in &mut hints {
        if value.0 != t.feedback() {
            value.0 = t.feedback().to_owned();
        }
        tint.0 = if t.ready() {
            MINT
        } else if !t.align() && t.progress() > t.band().1 {
            WARNING
        } else {
            GOLD
        };
    }
}

/// Output on this work card and on the drawer labels comes from the same
/// conversion curve used by dispatch. Keep projection and actual test
/// readings visibly distinct when the site runs out of headroom.
fn rack_card(p: &mut ChildSpawnerCommands, ui: &Style, s: &Session, detail: bool) {
    let w = s.work();
    let r = w.power;
    if r.spec.count == 0 {
        return;
    }
    let degraded = r.rack.degraded(r.spec.count);
    let tint = if degraded { GOLD } else { MINT };
    let summary = format!("{:.1} / {:.1} kW", r.available_kw(), r.spec.nominal_kw());
    if !detail {
        ui.metric(p, "Rack capacity", summary, tint);
        return;
    }
    p.spawn((
        Node {
            border_radius: BorderRadius::all(px(8.)),
            padding: UiRect::all(px(10.)),
            ..col(7.)
        },
        BackgroundColor(TILE),
    ))
    .with_children(|card| {
        ui.metric(card, "Rack capacity", summary, tint);
        // Draw the diagram in the same order as the physical stack.
        for i in (0..r.spec.count).rev() {
            let m = r.rack.modules[i];
            let color = if m.tripped {
                WARNING
            } else if m.isolated {
                DIM
            } else if m.factor() < 1. {
                GOLD
            } else {
                MINT
            };
            card.spawn(row(8.)).with_children(|line| {
                line.spawn(ui.label(
                    format!("P{}", i + 1),
                    14.,
                    if r.drawer == Some(i) { GOLD } else { PAPER },
                ));
                line.spawn((
                    Node {
                        border_radius: BorderRadius::MAX,
                        width: px(6.),
                        height: px(6.),
                        ..default()
                    },
                    BackgroundColor(color),
                ));
                line.spawn(ui.label(m.condition(), 13., color));
                line.spawn((
                    Node {
                        border_radius: BorderRadius::MAX,
                        flex_grow: 1.,
                        height: px(5.),
                        ..default()
                    },
                    BackgroundColor(INK),
                ))
                .with_child((
                    Node {
                        border_radius: BorderRadius::MAX,
                        width: percent(100. * m.factor()),
                        height: percent(100.),
                        ..default()
                    },
                    BackgroundColor(color),
                ));
                line.spawn(ui.label(format!("{:.1} kW", r.spec.slot_kw(m)), 14., PAPER));
            });
        }
    });
}

fn test_meter(p: &mut ChildSpawnerCommands, ui: &Style, w: &Work) {
    if let Some(load) = w.pulse {
        ui.metric(
            p,
            "Measured peak",
            format!("{:.1} kW", load.peak_kw),
            if load.peak_kw + 0.1 < load.target_kw {
                GOLD
            } else {
                MINT
            },
        );
        ui.metric(
            p,
            "Test input",
            format!("{:.1} Wh", load.input_kwh * 1000.),
            PAPER,
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn new_charging_sessions_change_the_warning_without_replacing_a_pressed_row() {
        let mut world = World::new();
        let row = Circuit::Row(0);
        let button = world
            .spawn((Button, Do(Action::SelectCircuit(row)), Interaction::Pressed))
            .id();
        let pilot = world
            .spawn((
                BreakerPilot(Circuit::Branch(2)),
                Visibility::Hidden,
                ChildOf(button),
            ))
            .id();
        let board = Board::new(8, 4, 3);
        for (drawing, count, message, visible) in [
            (1, 1, "Would stop 1 session", Visibility::Hidden),
            (5, 2, "Would stop 2 sessions", Visibility::Inherited),
            (
                0,
                0,
                "Tap the handle or pull down to switch off",
                Visibility::Hidden,
            ),
        ] {
            let readings = panel::Readings {
                drawing,
                at_risk: count,
                ..default()
            };
            for (mark, mut visibility) in world
                .query::<(&BreakerPilot, &mut Visibility)>()
                .iter_mut(&mut world)
            {
                visibility.set_if_neq(mark.visibility(board, readings));
            }
            assert_eq!(interruption(true, readings.at_risk).0, message);
            assert_eq!(world.get::<Visibility>(pilot), Some(&visible));
            assert_eq!(
                world.get::<Interaction>(button),
                Some(&Interaction::Pressed)
            );
        }
        assert_eq!(
            interruption(false, 2),
            ("Work bay stays live".into(), WARNING)
        );
    }

    #[test]
    #[cfg(not(target_arch = "wasm32"))]
    fn finishing_a_stroke_keeps_the_pressed_leave_button_until_confirmation() {
        let mut app = App::new();
        crate::live::register_assets(&mut app);
        app.add_plugins((MinimalPlugins, AssetPlugin::default()))
            .init_asset::<Image>()
            .init_asset::<Font>();
        let world = app.world_mut();
        let root = world.spawn(Node::default()).id();
        let assets = world.resource::<AssetServer>().clone();
        let ui = Style {
            font: default(),
            assets: &assets,
        };
        let mut mounted = None;
        let mut redraw = |world: &mut World, leave, hints| {
            let header = Header {
                root,
                compact: false,
                leave,
                shortcut: leave,
                practice: true,
                guided: false,
                title: "BAY 04".into(),
            };
            header.refresh(&mut world.commands(), &ui, &mut mounted, hints);
            world.flush();
            world
                .query::<(Entity, &ButtonAction)>()
                .iter(world)
                .filter_map(|(id, a)| (*a == Leave).then_some(id))
                .collect::<Vec<_>>()
        };
        let buttons = redraw(world, true, false);
        assert_eq!(buttons.len(), 1);
        let button = buttons[0];
        world.entity_mut(button).insert(Interaction::Pressed);
        assert_eq!(redraw(world, true, true), buttons);
        assert_eq!(
            world.get::<Interaction>(button),
            Some(&Interaction::Pressed)
        );
        assert!(redraw(world, false, false).is_empty());
        assert!(world.get_entity(button).is_err());
    }

    #[test]
    fn the_spare_label_points_to_the_right_shelf_position_on_both_screen_shapes() {
        let size = vec2(142., 32.);
        for (bounds, a, b) in [
            (
                Rect::new(5., 108., 384., 367.),
                vec2(325., 167.),
                vec2(266., 167.),
            ),
            (
                Rect::new(5., 108., 796., 635.),
                vec2(691., 251.),
                vec2(572., 251.),
            ),
        ] {
            for (part, other) in [(a, b), (b, a)] {
                let (origin, stem) = tag_position(bounds, part, size, true, part == b).unwrap();
                let tag = Rect::from_corners(origin, origin + size);
                assert_eq!(tag.intersect(bounds), tag);
                assert!(tag.max.y < part.y && !tag.contains(other));
                // The line is relative to the label's one-pixel inner border.
                assert_eq!(origin.x + 1. + stem.center().x, part.x);
                assert_eq!(origin.y + 1. + stem.max.y, part.y - 8.);
            }
        }
    }

    #[test]
    fn fasteners_face_outwards_and_flip_when_the_card_would_cover_the_button() {
        let bounds = Rect::new(5., 108., 384., 367.);
        let size = vec2(119., 32.);
        for (x, prefer_left, left) in [
            (225., false, false),
            (162., true, true),
            (128., true, false),
            (352., false, true),
            (25., true, false),
        ] {
            let part = vec2(x, 135.);
            let (origin, stem) = tag_position(bounds, part, size, false, prefer_left).unwrap();
            assert_eq!(origin.x + size.x < part.x, left);
            assert!(origin.x >= bounds.min.x && origin.x + size.x <= bounds.max.x);
            assert_eq!(origin.y + 1. + stem.center().y, part.y);
        }
        assert_eq!(
            tag_position(bounds, bounds.center(), Vec2::ZERO, false, false),
            None
        );
    }
}
