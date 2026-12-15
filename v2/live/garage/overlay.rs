//! A small work card, diegetic part targets and an incident/receipt surface.
use super::*;
use crate::live::inspect::{DIM, GOLD, INK, LINE, MINT, PAPER, TILE, WARNING};
use ButtonAction::*;
use bevy::ui::FocusPolicy;
use kilowatt_tycoon::components::{FaultType, LeadWear};

#[derive(Component)]
pub(super) struct Readout;
#[derive(Component)]
pub(super) struct Clock;
#[derive(Component)]
pub(super) struct Progress;
#[derive(Component)]
pub(super) struct Marker(usize);
#[derive(Component)]
pub(super) struct Stem;
#[derive(Component)]
pub(super) struct Ink(Color);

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
pub(super) fn canvas(w: &Window, scale: f32) -> Rect {
    let (width, height) = (w.width(), w.height());
    if compact(w, scale) {
        Rect::new(0., 40. * scale, width, height * 0.44)
    } else {
        Rect::new(
            0.,
            24. * scale,
            width - card_width(w, scale) * scale - 16. * scale,
            height - 32. * scale,
        )
    }
}
pub(super) fn in_scene(i: &Input, p: Vec2) -> bool {
    canvas(&i.window, i.scale.0).contains(p)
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
        BorderRadius::all(px(12.)),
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
                font: self.font.clone(),
                font_size: size,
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
    fn action(
        &self,
        p: &mut ChildSpawnerCommands,
        s: &Session,
        a: ButtonAction,
        kind: usize,
        small: bool,
    ) {
        let danger = matches!(a, Do(Action::ContinueLive) | SendAway(_));
        let badge = if a == PutDown || (s.briefing && a == Exit && s.occupancy != BayStatus::Free) {
            "Esc".to_string()
        } else if danger {
            "Y".to_string()
        } else if kind == 0 {
            "Enter".to_string()
        } else {
            kind.to_string()
        };
        let fill = if danger {
            Color::srgb_u8(127, 39, 35)
        } else if kind == 0 {
            GOLD
        } else {
            TILE
        };
        let text = if kind == 0 { INK } else { PAPER };
        let label = s.label(a);
        let height = if kind == 0 {
            if small { 39. } else { 48. }
        } else if small {
            32.
        } else {
            37.
        };
        p.spawn((
            Button,
            a,
            Ink(fill),
            Name::new(label.clone()),
            Node {
                height: px(height),
                padding: UiRect::horizontal(px(12.)),
                ..spaced()
            },
            BackgroundColor(fill),
            BorderRadius::all(px(8.)),
        ))
        .with_children(|r| {
            r.spawn(self.label(label, if kind == 0 { 16. } else { 14. }, text));
            r.spawn(self.label(
                badge,
                12.,
                if kind == 0 { INK.with_alpha(0.75) } else { DIM },
            ));
        });
    }
    fn small(
        &self,
        p: &mut ChildSpawnerCommands,
        label: &str,
        action: ButtonAction,
        selected: bool,
    ) {
        let color = if selected {
            MINT
        } else if matches!(action, Shift(_)) {
            INK
        } else {
            TILE
        };
        p.spawn((
            Button,
            Name::new(label.split_whitespace().collect::<Vec<_>>().join(" ")),
            action,
            Ink(color),
            Node {
                height: px(32.),
                flex_grow: 1.,
                padding: UiRect::horizontal(px(8.)),
                align_items: AlignItems::Center,
                justify_content: JustifyContent::Center,
                ..default()
            },
            BackgroundColor(color),
            BorderRadius::all(px(7.)),
        ))
        .with_child(self.label(label, 13., if selected { INK } else { PAPER }));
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
        if w.complete() {
            return ("Back in service", "check", MINT);
        }
        if self.paused {
            return ("Work paused", "pause", PAPER);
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
            if w.power.power_only {
                return ("Power service", "zap", MINT);
            }
            return match w.quote.fault {
                Some(FaultType::CableTheft) => ("Stolen cable", "warning", WARNING),
                Some(_) => ("Damaged cable", "warning", WARNING),
                None => ("Cable service", "wrench", MINT),
            };
        }
        if self.travelling() {
            return ("On the way", "pin", MINT);
        }
        if self.wide {
            return ("Work area", "sites", PAPER);
        }
        if self.packing && w.status == Status::Working {
            return ("Packing up", "wrench", GOLD);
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
        if w.verified {
            return ("Isolated", "lock", MINT);
        }
        ("Prepare the bay", "shield", PAPER)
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
        if self.paused && self.hold.is_some() {
            return "The bay is secured. The same worker can resume with the lock, tag and parts in place.".into();
        }
        if self.paused {
            return if w.can_cancel() {"Leaving keeps any charges and leaves the ticket open."}
              else if self.packing {"Return to the repair at any time. Parts already purchased stay paid for during this job."}
              else {"Packing up guides you through restoring the original hardware. Charges already incurred still apply."}.into();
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
        if self.briefing {
            use kilowatt_tycoon::components::DriverState;
            match self.occupancy {
                BayStatus::Occupied(_, DriverState::Charging) => return "Wait for the charge to finish, or end it now. The driver pays for energy already delivered.".into(),
                BayStatus::Occupied(_, DriverState::Arriving) => return "A driver is on the way. Let them finish their visit or turn them away before they park.".into(),
                BayStatus::Occupied(..) => return "Wait for the driver to leave or send them away to start work sooner.".into(),
                BayStatus::Clearing => return "Work can start once the lead is stowed and the vehicle pulls clear.".into(),
                BayStatus::Free => {}
            }
            if w.power.power_only {
                return "Inspect the DC drawers. Each one changes the power available to the next driver.".into();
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
                "{} could die opening this cabinet. Return to the panel to verify isolation, or deliberately accept the risk.",
                self.name()
            );
        }
        if self.incident() {
            return w.facts.into();
        }
        if self.travelling() {
            return format!(
                "{} is walking to {}. Service actions become available on arrival.",
                self.name(),
                if w.walking == Some(Location::Panel) {
                    "the supply panel"
                } else {
                    "the bay"
                }
            );
        }
        if self.wide {
            return "Choose the cabinet or its panel on the lot. Close the door before leaving the bay.".into();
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
        if self.deciding()
            || (self.guided
                && w.location == Location::Bay
                && (w.door || w.serviced())
                && !w.complete()
                && !w.tested()
                && self.detail.is_none()
                && !self.packing)
        {
            return self.evidence();
        }
        if self.locating() {
            return format!(
                "The work area is marked. Select the power panel for bay {:02}.",
                self.number
            );
        }
        if let Some(part) = self.detail {
            return match part {
                cabinet::Part::Fan=>"Twin impellers draw air through a replaceable filter. The fan bank stops when the supply is off.",
                _=>"The door harness connects the reader and display to this controller. The loom bends as the door swings.",
            }.into();
        }
        if w.door && w.shield_out && !self.packing && w.slots[w.head].proud {
            return "The amber stripe is showing. Reseat the cassette or risk a failed startup."
                .into();
        }
        if self.packing {
            if w.door && w.powered() {
                return "Live cabinet. Handling parts still risks a fatal incident.".into();
            }
            return if w.can_cancel() {"Originals restored. The job will remain open and any costs already incurred will stand."}
                else {"Restore the original parts and clear the site. Pause to return to the repair."}.into();
        }
        if w.location == Location::Panel && w.directory && !w.off && self.chosen {
            return match w.circuit {
                Circuit::Bay => format!(
                    "Bay {:02} selected. Other chargers keep their supply.",
                    self.number
                ),
                other => format!(
                    "{} bay {:02} at {:.1} kW. {}",
                    if other == Circuit::Both {
                        "Also affects"
                    } else {
                        "Only affects"
                    },
                    self.other.unwrap_or(0),
                    self.adjacent_load,
                    if other == Circuit::Neighbour {
                        "Your bay stays live."
                    } else {
                        "Shared outage."
                    }
                ),
            };
        }
        if w.complete() && w.power.power_only {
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
        if !w.power.power_only {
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
        if w.power.spec.count > 0 {
            let spec = w.power.spec;
            let color = if w.power.rack.degraded(spec.count) {
                GOLD
            } else {
                MINT
            };
            if !w.power.power_only {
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
        let fill = Color::srgb_u8(18, 35, 52);
        p.spawn((
            Callout,
            Name::new(format!("Part · {title}")),
            Button,
            a,
            Ink(fill),
            FocusPolicy::Block,
            Visibility::Hidden,
            Node {
                position_type: PositionType::Absolute,
                padding: UiRect::axes(px(10.), px(7.)),
                border: UiRect::all(px(1.)),
                ..default()
            },
            BackgroundColor(fill),
            BorderColor::all(GOLD.with_alpha(0.72)),
            BorderRadius::all(px(7.)),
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
    if w.location == Location::Panel {
        if w.directory {
            if w.lock && w.tag && !w.verified {
                pin(
                    Check,
                    if compact {
                        "Verify"
                    } else {
                        "Verify isolation"
                    },
                );
            } else if w.verified || (!w.off && (w.serviced() || s.packing)) {
                pin(
                    Directory,
                    if compact {
                        "Close door"
                    } else {
                        "Close panel door"
                    },
                );
            }
        }
        return;
    }
    if let Some(i) = w.power.drawer {
        pin(Drawer(i), &format!("Stow P{}", i + 1));
        return;
    }
    if s.detail.is_some() || s.packing {
        return;
    }
    if !w.door {
        match s.primary() {
            Some(Do(Action::Startup)) => pin(Action::Startup, "Run startup"),
            Some(Do(LoadTest)) => pin(LoadTest, "Run load test"),
            _ => (),
        }
        return;
    }
    if !w.shield_out {
        if w.serviced() {
            pin(Door, "Latch cabinet");
        } else if !w.power.power_only {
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
        if w.head == w.quote.target || w.power.power_only {
            pin(Fit, &s.label(Do(Fit)));
        } else {
            pin(Refit, &s.label(Do(Refit)));
        }
    } else if (slot.assembly == Assembly::Original
        && w.head == w.quote.target
        && !w.power.power_only)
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

fn sheet(p: &mut ChildSpawnerCommands, ui: &Style, s: &Session, small: bool, portrait: bool) {
    let w = s.work();
    let (title, icon, tint) = s.title();
    let (primary, options) = s.actions();
    p.spawn(row(10.)).with_children(|r| {
        r.spawn(ui.icon(icon, 23., tint));
        r.spawn(ui.label(title, if small { 21. } else { 24. }, PAPER));
    });
    if !s.briefing && !w.complete() && !s.incident() {
        let (state, tint) = if w.remaining > 0. && w.last == Some(Action::Check) {
            ("Checking…", GOLD)
        } else if w.verified {
            ("Verified", MINT)
        } else if w.powered() {
            ("Power live", WARNING)
        } else {
            ("Unverified", GOLD)
        };
        p.spawn((
            Node {
                padding: UiRect::axes(px(9.), px(8.)),
                ..spaced()
            },
            BackgroundColor(TILE),
            BorderRadius::all(px(7.)),
        ))
        .with_children(|r| {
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
    let color = if s.note.is_some()
        || w.status == Status::Warning
        || s.fatal()
        || matches!(w.test, Test::Failed(_))
    {
        WARNING
    } else {
        DIM
    };
    p.spawn(ui.label(s.guidance(), if small { 14. } else { 15. }, color));
    if portrait && !s.briefing && !s.paused {
        p.spawn((Clock, ui.label("", 14., PAPER)));
    }
    if let Some(t) = s.tool
        && !s.paused
    {
        instrument(p, ui, s, t, small);
        return;
    }
    if s.briefing && !s.paused && s.occupancy != BayStatus::Free {
        p.spawn(ui.label("Bay reserved. No new bookings until you leave.", 13., MINT));
    } else if s.briefing && !s.paused {
        if w.power.spec.count > 0 {
            rack_card(p, ui, s, w.power.power_only);
            if w.quote.fault.is_none() {
                p.spawn(row(6.)).with_children(|r| {
                    ui.small(
                        r,
                        &s.label(Do(Action::PowerJob)),
                        Do(Action::PowerJob),
                        false,
                    )
                });
            }
        }
        p.spawn(Node {
            padding: UiRect::vertical(px(2.)),
            ..col(8.)
        })
        .with_children(|q| {
            if w.power.power_only {
                ui.metric(q, "Reset", "Free".into(), MINT);
                ui.metric(
                    q,
                    "New module",
                    format!("${:.0} each", w.power.spec.module_price()),
                    GOLD,
                );
                return;
            }
            q.spawn(row(6.)).with_children(|r| {
                for i in 0..w.count {
                    let state = if i == w.quote.target && s.cut {
                        if w.quote.fault == Some(FaultType::CableTheft) {
                            "Missing".into()
                        } else {
                            "Cut".into()
                        }
                    } else {
                        format!("{}% worn", LeadWear::display_percent(w.original[i].wear()))
                    };
                    ui.small(
                        r,
                        &format!("Cable {}   ·   {state}", HEAD[i]),
                        Do(Action::Select(i)),
                        w.head == i,
                    );
                }
            });
            q.spawn(row(6.)).with_children(|r| {
                for i in 0..3 {
                    let a = Do(Action::Finish(i));
                    ui.small(r, &s.label(a), a, w.finish == i);
                }
            });
            if !w.guides[w.head] {
                q.spawn(row(6.)).with_children(|r| {
                    ui.small(
                        r,
                        if w.stock[w.head] {
                            "Swivel selected    +$85   ·   Remove"
                        } else {
                            "Add swivel guide    +$85"
                        },
                        Do(Action::Upgrade),
                        w.stock[w.head],
                    );
                });
            }
            if w.stock[w.head] {
                q.spawn(ui.label("30% less latch wear, 45% less wave flex", 13., MINT));
            }
            if s.practice {
                q.spawn(ui.label(
                    "Practice only. Your company save stays unchanged.",
                    13.,
                    DIM,
                ));
            }
            ui.metric(q, "Parts", format!("\u{24}{:.0}", w.next_price()), GOLD);
            if w.quote.hardware > w.quote.net {
                ui.metric(
                    q,
                    "Warranty credit",
                    format!("\u{24}{:.0}", w.quote.hardware - w.quote.net),
                    MINT,
                );
            }
            ui.metric(
                q,
                "Labour",
                if s.tech_available {
                    format!(
                        "Hero free  ·  Tech \u{24}{:.0}/h",
                        150. * w.quote.warranty.labor_cost_multiplier()
                    )
                } else {
                    "Technician busy".into()
                },
                PAPER,
            );
        });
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
        if !w.power.power_only {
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
        ui.metric(p, "Interruptions", w.interrupted.to_string(), PAPER);
        ui.metric(p, "Parts", format!("\u{24}{:.2}", w.parts), PAPER);
        ui.metric(p, "Labour", format!("\u{24}{:.2}", w.labour()), PAPER);
        if w.fees > 0. {
            ui.metric(p, "Callouts", format!("\u{24}{:.0}", w.fees), WARNING);
        }
        ui.metric(
            p,
            "Total paid",
            format!("\u{24}{:.2}", w.parts + w.labour() + w.fees),
            GOLD,
        );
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
    } else if !s.paused && !s.travelling() && !s.wide && !s.incident() && s.detail.is_none() {
        if w.location == Location::Bay && w.tested() {
            rack_card(p, ui, s, false);
            test_meter(p, ui, w);
        } else if w.door && !w.shield_out {
            rack_card(p, ui, s, false);
        }
        if w.location == Location::Panel && w.directory {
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
    if running || s.travelling() {
        p.spawn((
            Node {
                height: px(5.),
                width: percent(100.),
                ..default()
            },
            BackgroundColor(TILE),
            BorderRadius::all(px(3.)),
        ))
        .with_child((
            Progress,
            Node {
                height: percent(100.),
                width: percent(0.),
                ..default()
            },
            BackgroundColor(MINT),
            BorderRadius::all(px(3.)),
        ));
    }
    if let Some(a) = primary {
        ui.action(p, s, a, 0, small);
    }
    for (i, a) in options.iter().enumerate() {
        ui.action(p, s, *a, i + 1, small);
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
) {
    let Some(s) = garage.active.as_ref() else {
        prior.clear();
        return;
    };
    let w = s.work();
    let key = format!(
        "{:?}|{}|{:?}|{:?}|{}|{:?}|{}|{}|{:?}|{:?}|{}|{}|{}",
        s.ui_root,
        w.ticket_step,
        (
            s.guided,
            s.primary(),
            w.power.power_only,
            s.occupancy,
            w.pulse
                .map(|p| ((p.peak_kw * 10.) as u32, (p.input_kwh * 10000.) as u32))
        ),
        (s.options(), w.power.rack.modules.map(|m| m.condition())),
        s.guidance(),
        window.physical_size(),
        scale.0,
        w.remaining > 0.,
        s.detail,
        w.status,
        s.paused,
        s.wide,
        s.travelling()
    );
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
    commands
        .entity(s.ui_root)
        .despawn_related::<Children>()
        .with_children(|root| {
            toolbar(root, &ui, s, compact, show, window.width() / scale.0);
            work_card(root, &ui, s, compact, small, width);
            if show && !s.briefing && s.tool.is_none() && w.remaining <= 0. {
                targets(root, &ui, s, compact);
            }
        });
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
    let title = if compact {
        format!("BAY {:02}", s.number)
    } else if w.power.power_only {
        format!("BAY {:02}    /    DC", s.number)
    } else {
        format!("BAY {:02}   /   {}", s.number, HEAD[w.quote.target])
    };
    root.spawn((
        Node {
            position_type: PositionType::Absolute,
            left: px(16.),
            top: px(14.),
            padding: UiRect::axes(px(14.), px(10.)),
            width: auto(),
            height: px(47.),
            align_items: AlignItems::Center,
            border: UiRect::all(px(1.)),
            column_gap: px(11.),
            ..default()
        },
        badge(),
    ))
    .with_children(|r| {
        if !compact {
            r.spawn(ui.icon("wrench", 20., GOLD));
        }
        r.spawn(ui.label(if s.practice { "PRACTICE" } else { "GARAGE" }, 15., GOLD));
        r.spawn(ui.label(title, 14., PAPER));
        if s.can_guide() && w.remaining <= 0. && !s.travelling() {
            ui.small(
                r,
                match (s.guided, compact) {
                    (true, true) => "Hints on",
                    (false, true) => "Hints",
                    (true, false) => "Hints on   G",
                    (false, false) => "Show hints   G",
                },
                Guidance,
                s.guided,
            );
        }
    });
    if show && !s.briefing {
        ticket(root, ui, s, compact);
    }
    if compact && show && !s.briefing {
        if !s.travelling() && s.tool.is_none() && w.remaining <= 0. {
            root.spawn((
                Node {
                    position_type: PositionType::Absolute,
                    top: px(67.),
                    right: px(9.),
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
    if !compact {
        root.spawn((
            Node {
                position_type: PositionType::Absolute,
                left: px(16.),
                bottom: px(14.),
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
            r.spawn((Clock, ui.label("", 14., PAPER)));
            if show && !s.briefing {
                if !s.travelling() && s.tool.is_none() && w.remaining <= 0. {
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
        if show && s.briefing && view_width > 1160. {
            root.spawn((
                Node {
                    position_type: PositionType::Absolute,
                    left: px(16.),
                    top: px(68.),
                    padding: UiRect::axes(px(11.), px(6.)),
                    ..default()
                },
                BackgroundColor(INK.with_alpha(0.78)),
                BorderRadius::all(px(7.)),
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
) {
    let w = s.work();
    let center = w.status == Status::Warning || s.paused || s.incident();
    if compact {
        root.spawn((
            Node {
                position_type: PositionType::Absolute,
                left: px(0.),
                right: px(0.),
                top: percent(44.),
                bottom: px(0.),
                border: UiRect::top(px(1.)),
                ..default()
            },
            BackgroundColor(INK),
            BorderColor::all(LINE),
            Pickable::IGNORE,
        ));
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
            top: if compact { percent(45.) } else { px(12.) },
            bottom: px(12.),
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
                    width: if !compact && center {
                        px(395.)
                    } else {
                        percent(100.)
                    },
                    max_height: percent(100.),
                    overflow: Overflow::scroll_y(),
                    padding: UiRect::all(px(if small { 13. } else { 18. })),
                    border: UiRect::all(px(1.)),
                    ..col(if small { 7. } else { 11. })
                },
                badge(),
                Interaction::None,
                FocusPolicy::Block,
            ))
            .with_children(|p| sheet(p, ui, s, small, compact));
    });
}

fn targets(root: &mut ChildSpawnerCommands, ui: &Style, s: &Session, compact: bool) {
    part_tags(root, ui, s, compact);
    for i in 0..12 {
        root.spawn((
            Marker(i),
            Pickable::IGNORE,
            Visibility::Hidden,
            Node {
                position_type: PositionType::Absolute,
                width: px(20.),
                height: px(20.),
                border: UiRect::all(px(2.)),
                ..default()
            },
            BackgroundColor(INK.with_alpha(0.65)),
            BorderColor::all(PAPER),
            BorderRadius::MAX,
            shadow(),
        ));
    }
    root.spawn((
        Callout,
        Pickable::IGNORE,
        Visibility::Hidden,
        Node {
            position_type: PositionType::Absolute,
            padding: UiRect::axes(px(10.), px(6.)),
            ..default()
        },
        BackgroundColor(INK.with_alpha(0.96)),
        BorderRadius::all(px(6.)),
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
    cart: bool,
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
    if (cart || left.max(right) < edge) && above.max(below) >= edge {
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
    mut buttons: Query<(&Interaction, &Ink, &mut BackgroundColor)>,
) {
    let Some(s) = garage.active.as_ref() else {
        return;
    };
    let w = s.work();
    let time = w.elapsed as u32;
    for e in &times {
        if let Ok(mut t) = text.get_mut(e) {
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
            100. * if s.travelling() {
                1. - s.distance_left / s.route_length.max(0.001)
            } else {
                w.progress()
            },
        );
    }
    for (i, c, mut bg) in &mut buttons {
        let f = match *i {
            Interaction::Pressed => 0.28,
            Interaction::Hovered => 0.14,
            _ => 0.,
        };
        bg.0 = c.0.mix(&Color::WHITE, f);
    }
    let active = s.hot.or_else(|| {
        s.targets
            .iter()
            .copied()
            .find(|t| Some(t.action) == s.suggested_spot())
    });
    let pinned = |a| callouts.iter().any(|(_, _, _, _, p)| p.copied() == Some(a));
    for (m, mut n, mut b, mut v) in &mut markers {
        let Some(t) = s.targets.get(m.0) else {
            *v = Visibility::Hidden;
            continue;
        };
        let selected = active == Some(*t);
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
    let rect = canvas(&window, scale.0);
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
            let on_cart = matches!(t.action, Do(Action::Fit | Action::Refit));
            let Some((origin, line)) =
                tag_position(bounds, part, size, on_cart, w.shield_out && w.head == 1)
            else {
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
        let label = match t.action {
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

fn instrument(p: &mut ChildSpawnerCommands, ui: &Style, s: &Session, t: tool::Tool, small: bool) {
    let w = s.work();
    let (lo, hi) = t.band();
    p.spawn((
        Node {
            padding: UiRect::all(px(13.)),
            ..col(9.)
        },
        BackgroundColor(TILE),
        BorderRadius::all(px(8.)),
    ))
    .with_children(|panel| {
        panel.spawn(spaced()).with_children(|row| {
            row.spawn(ui.label(format!("CABLE {}", HEAD[w.head]), 12., DIM));
            row.spawn((Hint, ui.label(t.feedback(), 14., GOLD)));
        });
        panel
            .spawn((
                Node {
                    width: percent(100.),
                    height: px(25.),
                    margin: UiRect::vertical(px(4.)),
                    ..default()
                },
                BackgroundColor(INK),
                BorderRadius::all(px(4.)),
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
                    band(lo, hi),
                    BackgroundColor(MINT.with_alpha(0.57)),
                    BorderRadius::all(px(3.)),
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
                        position_type: PositionType::Absolute,
                        left: percent(t.progress() * 98.),
                        top: px(-4.),
                        height: px(33.),
                        width: percent(2.),
                        ..default()
                    },
                    BackgroundColor(PAPER),
                    BorderRadius::all(px(3.)),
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
    if t.action == Action::Fit {
        ui.metric(
            p,
            "Parts on fit",
            format!("\u{24}{:.0}", w.next_price()),
            GOLD,
        );
    }
    ui.action(p, s, Apply, 0, small);
    ui.action(p, s, PutDown, 1, small);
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
            padding: UiRect::all(px(10.)),
            ..col(7.)
        },
        BackgroundColor(TILE),
        BorderRadius::all(px(8.)),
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
                        width: px(6.),
                        height: px(6.),
                        ..default()
                    },
                    BorderRadius::MAX,
                    BackgroundColor(color),
                ));
                line.spawn(ui.label(m.condition(), 13., color));
                line.spawn((
                    Node {
                        flex_grow: 1.,
                        height: px(5.),
                        ..default()
                    },
                    BackgroundColor(INK),
                    BorderRadius::MAX,
                ))
                .with_child((
                    Node {
                        width: percent(100. * m.factor()),
                        height: percent(100.),
                        ..default()
                    },
                    BackgroundColor(color),
                    BorderRadius::MAX,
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
