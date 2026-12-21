//! Docked presentation of the game's existing charger menu. No local
//! selection, transactions, dispatch queue or action observers.
use bevy::{
    prelude::*,
    ui::{FocusPolicy, UiSystems, Val2},
};
use kilowatt_tycoon::ui::input::{Button, Interaction};
use kilowatt_tycoon::{
    components::{
        BelongsToSite, Charger, ChargerEconomy, ChargerState, Driver, DriverState, FaultType,
        LeadWear, ServiceTask, VehicleType,
    },
    resources::{
        BuildState, GameClock, HeroActivity, MultiSiteManager,
        PHOTOVOLTAIC_CANOPY_FAULT_MULTIPLIER, PHOTOVOLTAIC_CANOPY_KW_PER_CHARGER, PlayerProfile,
        TechnicianRate,
    },
    ui::{
        self, DockedInspector, RadialMenu, RadialMenuAction as Action, RadialMenuButton, fault_text,
    },
};

use super::connector_icon::Plug;
use super::connector_status::Condition;
use super::control::ButtonFace;
use super::host::{Orders, Patrol, UnitOrder};
use kilowatt_tycoon::components::SeveredCable;
use kwt_engine::rf::LinkState;
mod network;

pub(super) const INK: Color = Color::srgb_u8(13, 22, 34);
pub(super) const PANEL: Color = Color::srgb_u8(19, 31, 47);
pub(super) const TILE: Color = Color::srgb_u8(28, 44, 63);
pub(super) const LINE: Color = Color::srgb_u8(51, 70, 93);
pub(super) const PAPER: Color = Color::srgb_u8(239, 246, 254);
pub(super) const DIM: Color = Color::srgb_u8(171, 190, 211);
pub(super) const MUTED: Color = Color::srgb_u8(130, 147, 168);
pub(super) const GOLD: Color = Color::srgb_u8(255, 196, 66);
pub(super) const MINT: Color = Color::srgb_u8(108, 227, 178);
pub(super) const WARNING: Color = Color::srgb_u8(255, 131, 115);
/// Calm conditions that are not faults: a restart or a lost link.
pub(super) const SKY: Color = Color::srgb_u8(121, 196, 243);

pub(super) const DOCK_WIDTH: f32 = 352.;
const SHORTCUT_SCALE: f32 = 0.75;

// The HUD shrinks to fit a 1600×900 desktop. Let the inspector and
// connector dialog use more of a short landscape screen for touch.
pub(super) fn inspection_scale(ui_scale: f32) -> f32 {
    (0.58 / ui_scale).clamp(1., 1.4)
}

#[derive(Component, Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Command {
    Close,
    Focus,
    Meter,
    Cable,
    Previous,
    Next,
}

impl Command {
    fn view_label(self, active: bool, compact: bool) -> Option<&'static str> {
        let (short, full) = match self {
            Self::Focus => ("Focus", "Focus [Z]"),
            Self::Meter if active => ("Back", "Back [M]"),
            Self::Meter => ("Meter", "Meter [M]"),
            Self::Cable if active => ("Back", "Back [K]"),
            Self::Cable => ("Cable", "Cable [K]"),
            Self::Previous | Self::Next | Self::Close => return None,
        };
        Some(if compact { short } else { full })
    }
}

#[derive(Component)]
struct InspectorButton;

#[derive(Component, Default)]
pub(super) struct Details {
    unit: Option<Entity>,
    open: bool,
}

impl Details {
    pub(super) fn back(&mut self, selected: Entity) -> bool {
        self.unit == Some(selected) && std::mem::take(&mut self.open)
    }
}

#[derive(Component)]
enum Section {
    Live,
    Session,
    Fault,
    ServiceActions,
    Details,
}

#[derive(Component, Clone, Copy)]
enum ButtonIcon {
    Focus,
    Meter,
    Cable,
    Lock,
    Wrench,
}

impl ButtonIcon {
    fn spawn(self, row: &mut ChildSpawnerCommands, assets: &AssetServer) {
        let (path, size, color) = match self {
            Self::Focus => ("kw://v2/art/icons/focus.png", 22., PAPER),
            Self::Meter => ("kw://v2/art/icons/gauge.png", 22., PAPER),
            Self::Cable => ("kw://v2/art/icons/plug.png", 22., PAPER),
            Self::Lock => ("kw://v2/art/icons/lock.png", 13., MUTED),
            Self::Wrench => ("kw://v2/art/icons/wrench.png", 19., MINT),
        };
        row.spawn((
            self,
            ImageNode {
                color,
                ..ImageNode::new(assets.load(path))
            },
            Node {
                width: px(size),
                height: px(size),
                flex_shrink: 0.,
                margin: UiRect::right(px(6.)),
                ..default()
            },
            Pickable::IGNORE,
        ));
    }
}

#[derive(Component, Clone, Copy, Debug)]
enum Field {
    Name,
    Spec,
    Status,
    Power,
    Health,
    Reliability,
    Coverage,
    Garage,
    SessionTitle,
    Driver,
    Progress,
    Rate,
    Today,
    Lifetime,
    Sessions,
    Revenue,
    Tech,
    Guidance,
}

#[derive(Component)]
enum Gauge {
    Power,
    Charge,
}

pub(super) fn install(app: &mut App) {
    if app
        .world()
        .contains_resource::<kilowatt_tycoon::network::Session>()
    {
        network::install(app);
    }
    app.add_systems(
        PostUpdate,
        (
            mount,
            visibility,
            sections,
            refresh,
            connectors,
            style_buttons,
        )
            .chain()
            .after(super::lens_controls)
            .before(UiSystems::Prepare),
    );
}

// Remember the selected charger for Manage → Garage. Hide its controls
// while the player chooses an action or uses the camera in the same corner.
fn visibility(
    mode: Res<super::ViewMode>,
    scale: Res<UiScale>,
    window: Single<&Window, With<bevy::window::PrimaryWindow>>,
    workshop: Query<(), With<super::workshop::Workshop>>,
    mut inspectors: Query<(&mut Node, &mut UiTransform), With<DockedInspector>>,
) {
    let display = if mode.manage || mode.view_controls || !workshop.is_empty() {
        Display::None
    } else {
        Display::Flex
    };
    // Fit the live content instead of stretching a short panel to the lot.
    let factor = inspection_scale(scale.0);
    let limit = px(((window.height() / scale.0 - 180.) / factor).clamp(130., 703.));
    // Bevy scales around the center. Keep the top-right corner anchored.
    let shift = 50. * (factor - 1.);
    for (mut node, mut transform) in &mut inspectors {
        transform.set_if_neq(UiTransform {
            scale: Vec2::splat(factor),
            translation: Val2::percent(-shift, shift),
            ..default()
        });
        if node.max_height != limit {
            node.max_height = limit;
        }
        if node.display != display {
            node.display = display;
        }
    }
}

fn sections(
    menu: Query<&RadialMenu, With<DockedInspector>>,
    (chargers, drivers): (Query<&Charger>, Query<&Driver>),
    tech: Res<kilowatt_tycoon::resources::TechnicianState>,
    session: Option<Res<kilowatt_tycoon::network::Session>>,
    mut toggle: Query<(&mut Details, Ref<Interaction>, &Children)>,
    mut sections: Query<(&Section, &mut Node)>,
    mut labels: Query<&mut Text>,
) {
    let (Ok(menu), Ok((mut details, interaction, children))) = (menu.single(), toggle.single_mut())
    else {
        return;
    };
    let entity = menu.charger_entity;
    let Ok(charger) = chargers.get(entity) else {
        return;
    };
    if details.unit != Some(entity) {
        details.unit = Some(entity);
        details.open = false;
    } else if interaction.is_changed() && *interaction == Interaction::Pressed {
        details.open = !details.open;
    }
    let caption = if details.open {
        "‹   Back to charger"
    } else if session.is_none() {
        "Usage & cable protection   ›"
    } else {
        "Usage history   ›"
    };
    for child in children.iter() {
        if let Ok(mut text) = labels.get_mut(child) {
            text.set_if_neq(Text::new(caption));
        }
    }
    let rack = session
        .as_deref()
        .and_then(|s| s.rack_offer(charger.grid_position))
        .is_some();
    let fault = charger.current_fault.is_some()
        || tech.is_charger_queued(entity)
        || charger.connectors.callout.is_some();
    // Give repair actions the space used by the empty session. Keep the
    // visit visible while a driver is present, including a stuck plug.
    let session = (!fault && !rack)
        || charger.connectors.jammed
        || charger.idle.is_some_and(|idle| idle.end.is_none())
        || drivers
            .iter()
            .any(|driver| driver.assigned_charger == Some(entity));
    for (section, mut node) in &mut sections {
        let show = match section {
            Section::Live => !details.open,
            Section::Session => !details.open && session,
            Section::Fault => !details.open && fault,
            Section::ServiceActions => !details.open && (fault || rack),
            Section::Details => details.open,
        };
        let display = if show { Display::Flex } else { Display::None };
        if node.display != display {
            node.display = display;
        }
    }
}

fn row() -> Node {
    Node {
        width: percent(100.),
        align_items: AlignItems::Center,
        justify_content: JustifyContent::SpaceBetween,
        column_gap: px(8.),
        flex_shrink: 0.,
        ..default()
    }
}

fn column(gap: f32) -> Node {
    Node {
        flex_direction: FlexDirection::Column,
        row_gap: px(gap),
        flex_shrink: 0.,
        ..default()
    }
}

fn card() -> impl Bundle {
    (
        Node {
            border_radius: BorderRadius::all(px(10.)),
            padding: UiRect::axes(px(14.), px(10.)),
            ..column(7.)
        },
        BackgroundColor(TILE),
    )
}

fn label(font: &Handle<Font>, value: &str, size: f32, color: Color) -> impl Bundle {
    (
        Text::new(value),
        TextFont {
            font: font.clone().into(),
            font_size: FontSize::Px(size),
            ..default()
        },
        TextColor(color),
        Pickable::IGNORE,
    )
}

fn field(font: &Handle<Font>, key: Field, size: f32) -> impl Bundle {
    (
        key,
        Name::new(format!("Inspector/{key:?}")),
        label(font, "", size, PAPER),
    )
}

fn reading(parent: &mut ChildSpawnerCommands, font: &Handle<Font>, name: &str, key: Field) {
    parent.spawn(row()).with_children(|r| {
        r.spawn(label(font, name, 14., DIM));
        r.spawn(field(font, key, 15.));
    });
}

fn track(parent: &mut ChildSpawnerCommands, gauge: Gauge, color: Color) {
    parent
        .spawn((
            Node {
                border_radius: BorderRadius::all(px(3.)),
                width: percent(100.),
                height: px(6.),
                flex_shrink: 0.,
                ..default()
            },
            BackgroundColor(INK),
        ))
        .with_child((
            gauge,
            Node {
                border_radius: BorderRadius::all(px(3.)),
                width: px(0.),
                height: percent(100.),
                ..default()
            },
            BackgroundColor(color),
        ));
}

fn button(grow: bool, height: f32) -> impl Bundle {
    (
        Button,
        InspectorButton,
        Node {
            border_radius: BorderRadius::all(px(7.)),
            height: px(height),
            min_width: px(height),
            flex_shrink: 0.,
            flex_grow: if grow { 1. } else { 0. },
            flex_basis: px(0.),
            justify_content: JustifyContent::Center,
            align_items: AlignItems::Center,
            border: ButtonFace::border(),
            ..default()
        },
        ButtonFace::STANDARD.paint(Interaction::None),
    )
}

fn mount(
    mut commands: Commands,
    roots: Query<Entity, Added<DockedInspector>>,
    session: Option<Res<kilowatt_tycoon::network::Session>>,
    assets: Res<AssetServer>,
) {
    for root in &roots {
        let font = &assets.load("kw://v2/art/Lato-Bold.ttf");
        commands
            .entity(root)
            .insert((
                Node {
                    border_radius: BorderRadius::all(px(16.)),
                    position_type: PositionType::Absolute,
                    right: px(16.),
                    top: px(112.),
                    width: px(DOCK_WIDTH),
                    max_height: px(703.),
                    padding: UiRect::axes(px(16.), px(14.)),
                    border: UiRect::all(px(1.)),
                    overflow: Overflow::scroll_y(),
                    ..column(7.)
                },
                GlobalZIndex(400),
                Interaction::None,
                FocusPolicy::Block,
                BackgroundColor(PANEL.with_alpha(0.985)),
                BorderColor::all(LINE),
                BoxShadow::new(
                    Color::BLACK.with_alpha(0.28),
                    px(0.),
                    px(8.),
                    px(0.),
                    px(22.),
                ),
            ))
            .with_children(|panel| {
                panel.spawn(row()).with_children(|title| {
                    title
                        .spawn((
                            button(false, 38.),
                            Command::Previous,
                            Name::new("Previous charger"),
                        ))
                        .with_child(label(font, "‹", 26., PAPER));
                    title
                        .spawn(Node {
                            flex_grow: 1.,
                            align_items: AlignItems::Center,
                            ..column(2.)
                        })
                        .with_children(|id| {
                            id.spawn(field(font, Field::Name, 23.));
                            id.spawn(field(font, Field::Spec, 13.));
                        });
                    title
                        .spawn((button(false, 38.), Command::Next, Name::new("Next charger")))
                        .with_child(label(font, "›", 26., PAPER));
                    title
                        .spawn((
                            button(false, 36.),
                            Command::Close,
                            Name::new("Close inspector"),
                        ))
                        .with_child(label(font, "×", 23., PAPER));
                });
                panel.spawn(row()).with_children(|nav| {
                    for (command, icon, name) in [
                        (Command::Focus, ButtonIcon::Focus, "Focus charger"),
                        (Command::Meter, ButtonIcon::Meter, "Meter view"),
                        (Command::Cable, ButtonIcon::Cable, "Cable view"),
                    ] {
                        nav.spawn((button(true, 44.), command, Name::new(name)))
                            .with_children(|action| {
                                icon.spawn(action, &assets);
                                action.spawn((
                                    Name::new(format!("Reading/Charger/{command:?}")),
                                    label(font, "", 15., PAPER),
                                    TextLayout::default().with_no_wrap(),
                                ));
                            });
                    }
                });
                panel.spawn(card()).with_children(|power| {
                    power.spawn(row()).with_children(|r| {
                        r.spawn(field(font, Field::Status, 16.));
                        r.spawn(field(font, Field::Power, 18.));
                    });
                    track(power, Gauge::Power, GOLD);
                    if session.is_some() {
                        network::controls(power, font);
                    }
                    power.spawn(row()).with_children(|r| {
                        r.spawn(field(font, Field::Health, 14.));
                        r.spawn(field(font, Field::Reliability, 14.));
                    });
                    power.spawn((
                        field(font, Field::Coverage, 13.),
                        Node {
                            display: Display::None,
                            ..default()
                        },
                    ));
                    power.spawn(row()).with_children(|r| {
                        for (index, name, reading) in [
                            (0, "Inspect connector", "Inspector/Connector"),
                            (1, "Inspect connector B", "Inspector/ConnectorB"),
                        ] {
                            r.spawn((
                                Button,
                                ButtonFace::STANDARD.paint(Interaction::None),
                                super::workshop::Open(index),
                                Name::new(name),
                                Node {
                                    border_radius: BorderRadius::all(px(7.)),
                                    flex_grow: 1.,
                                    flex_basis: px(0.),
                                    min_width: px(0.),
                                    height: px(46.),
                                    border: ButtonFace::border(),
                                    justify_content: JustifyContent::Center,
                                    align_items: AlignItems::Center,
                                    column_gap: px(3.),
                                    ..default()
                                },
                            ))
                            .with_children(|button| {
                                let plug =
                                    Plug(kilowatt_tycoon::components::ConnectorStandard::J1772);
                                button.spawn(plug.icon(27.));
                                button.spawn((
                                    Name::new(reading),
                                    label(font, "", 13., PAPER),
                                    TextLayout::default().with_no_wrap(),
                                ));
                            });
                        }
                    });
                });
                if session.is_none() {
                    panel
                        .spawn((
                            Button,
                            InspectorButton,
                            super::garage::Open,
                            Name::new("Garage · work on site"),
                            Node {
                                border_radius: BorderRadius::all(px(8.)),
                                width: percent(100.),
                                height: px(42.),
                                flex_shrink: 0.,
                                align_items: AlignItems::Center,
                                justify_content: JustifyContent::Center,
                                border: ButtonFace::border(),
                                ..default()
                            },
                            ButtonFace::SERVICE.paint(Interaction::None),
                        ))
                        .with_children(|r| {
                            ButtonIcon::Wrench.spawn(r, &assets);
                            ButtonIcon::Lock.spawn(r, &assets);
                            r.spawn(field(font, Field::Garage, 15.));
                        });
                }
                panel
                    .spawn((Section::Session, column(9.)))
                    .with_children(|session| {
                        session.spawn(row()).with_children(|r| {
                            r.spawn(field(font, Field::SessionTitle, 13.));
                            r.spawn(field(font, Field::Rate, 14.));
                        });
                        session.spawn(row()).with_children(|r| {
                            r.spawn(field(font, Field::Driver, 15.));
                            r.spawn(field(font, Field::Progress, 14.));
                        });
                        track(session, Gauge::Charge, MINT);
                    });
                panel
                    .spawn((Section::Live, column(7.)))
                    .with_children(|service| {
                        service.spawn((Section::Fault, row())).with_children(|r| {
                            r.spawn(label(font, "TECHNICIAN", 13., DIM));
                            r.spawn(field(font, Field::Tech, 14.));
                        });
                        service.spawn(field(font, Field::Guidance, 14.));
                        service.spawn(row()).with_children(|r| {
                            r.spawn((
                                button(true, 38.),
                                super::host::Order::Unit,
                                Name::new("Send hero"),
                            ))
                            .with_children(|button| {
                                ButtonIcon::Lock.spawn(button, &assets);
                                button.spawn((
                                    label(font, "", 15., MINT),
                                    Name::new("Inspector/Hero"),
                                ));
                            });
                        });
                        service
                            .spawn((Section::ServiceActions, row()))
                            .with_children(|r| {
                                for action in [Action::Reboot, Action::Dispatch] {
                                    r.spawn((
                                        button(true, 38.),
                                        RadialMenuButton { action },
                                        Name::new(if action == Action::Reboot {
                                            "Reboot charger"
                                        } else {
                                            "Dispatch technician"
                                        }),
                                    ))
                                    .with_children(|button| {
                                        ButtonIcon::Lock.spawn(button, &assets);
                                        button.spawn((
                                            label(font, "", 14., PAPER),
                                            Name::new(if action == Action::Reboot {
                                                "Inspector/Restart"
                                            } else {
                                                "Inspector/Service"
                                            }),
                                        ));
                                    });
                                }
                            });
                    });
                panel.spawn(row()).with_children(|r| {
                    r.spawn((
                        button(true, 37.),
                        Details::default(),
                        Name::new("Charger details"),
                    ))
                    .with_child(label(font, "", 14., PAPER));
                });
                panel
                    .spawn((Section::Details, card()))
                    .with_children(|usage| {
                        reading(usage, font, "Sessions", Field::Sessions);
                        reading(usage, font, "Energy today", Field::Today);
                        reading(usage, font, "Lifetime energy", Field::Lifetime);
                        reading(usage, font, "Charging revenue", Field::Revenue);
                    });
                if session.is_none() {
                    panel.spawn((Section::Details, row())).with_children(|r| {
                        r.spawn((
                            button(true, 42.),
                            RadialMenuButton {
                                action: Action::UpgradeAntiTheft,
                            },
                            Name::new("Cable protection"),
                        ))
                        .with_children(|button| {
                            ButtonIcon::Lock.spawn(button, &assets);
                            button.spawn(label(font, "", 15., PAPER));
                        });
                    });
                }
            });
    }
}

pub(super) fn power(kw: f32) -> String {
    format!("{kw:.1}").trim_end_matches(".0").to_owned()
}

// Keep A and B in physical order even while the keyboard shortcut follows
// a charging driver or the lead that needs service.
fn connectors(
    menu: Query<&RadialMenu, With<DockedInspector>>,
    chargers: Query<(&Charger, Has<SeveredCable>)>,
    scale: Res<UiScale>,
    mut buttons: Query<(
        &super::workshop::Open,
        &Interaction,
        &Children,
        &mut Node,
        &mut BackgroundColor,
        &mut BorderColor,
    )>,
    mut plugs: Query<&mut Plug>,
    mut labels: Query<&mut Text>,
) {
    let Ok(menu) = menu.single() else { return };
    let Ok((c, cut)) = chargers.get(menu.charger_entity) else {
        return;
    };
    let leads = c.lead_set();
    for (&super::workshop::Open(i), interaction, children, mut node, mut bg, mut border) in
        &mut buttons
    {
        let present = i < leads.count();
        let display = if present {
            Display::Flex
        } else {
            Display::None
        };
        if node.display != display {
            node.display = display;
        }
        let condition = present.then(|| Condition::installed(c, i, cut));
        if let Some(state) = condition {
            let (fill, edge) = ButtonFace::connector(state.severity).paint(*interaction);
            bg.set_if_neq(fill);
            border.set_if_neq(edge);
        }
        for child in children {
            if present && let Ok(mut icon) = plugs.get_mut(*child) {
                icon.set_if_neq(Plug(leads.standard(i)));
            }
            if let Ok(mut text) = labels.get_mut(*child) {
                let value = condition.map_or_else(String::new, |state| {
                    let head = if leads.b.is_some() {
                        [" A", " B"][i]
                    } else {
                        ""
                    };
                    let key = if scale.0 >= SHORTCUT_SCALE && i == lead(c) {
                        " [I]"
                    } else {
                        ""
                    };
                    let name = leads.standard(i).name();
                    format!("Inspect {name}{head}{key}\n{}", state.reading())
                });
                text.set_if_neq(Text::new(value));
            }
        }
    }
}

/// Keep the live plug in focus during a visit. Once damage is known, the
/// inspector, cable camera and bench should open the lead on the ticket,
/// even when the other lead has accumulated more wear.
pub(super) fn lead(c: &Charger) -> usize {
    if c.connectors.engaged.is_none()
        && (c.fault_is_detected
            || c.fault_discovered
            || c.current_fault == Some(FaultType::CableTheft))
        && matches!(
            c.current_fault,
            Some(FaultType::CableDamage | FaultType::CableTheft)
        )
    {
        c.service_head()
    } else {
        c.inspection_head()
    }
}

#[cfg(test)]
#[test]
fn inspect_follows_known_damage_then_returns_to_the_most_worn_lead() {
    let mut c = Charger::default();
    c.connectors.heads[1].latch = 0.43;
    c.current_fault = Some(FaultType::CableDamage);
    c.connectors.damaged_head = Some(0);
    c.fault_is_detected = false;
    assert_eq!(lead(&c), 1);
    c.fault_is_detected = true;
    assert_eq!(lead(&c), 0);
    c.connectors.engaged = Some(1);
    assert_eq!(lead(&c), 1);
    c.connectors.engaged = None;
    c.current_fault = Some(FaultType::CableTheft);
    assert_eq!(lead(&c), 0);
    c.current_fault = Some(FaultType::CableDamage);
    c.repair_connector(FaultType::CableDamage);
    c.current_fault = None;
    assert_eq!(lead(&c), 1);
}

fn progress(driver: &Driver) -> f32 {
    if driver.charge_needed_kwh > 0. {
        driver.charge_progress()
    } else {
        0.
    }
}

fn finished(driver: &Driver) -> bool {
    matches!(
        driver.state,
        DriverState::Complete | DriverState::LeftAngry | DriverState::Leaving
    )
}

fn session(driver: &Driver) -> String {
    let vehicle = match driver.vehicle_type {
        VehicleType::Suv => "SUV".to_string(),
        other => format!("{other:?}"),
    };
    let vehicle = format!("{vehicle} · {}", driver.port().inlet.name());
    let state = match driver.state {
        DriverState::Arriving => "Arriving",
        DriverState::Queued | DriverState::WaitingForCharger => "Waiting",
        DriverState::Frustrated => "Frustrated",
        DriverState::Charging => {
            let pack = driver.battery();
            return format!(
                "{vehicle}  ·  {:.0}% → {:.0}%",
                pack.soc * 100.,
                pack.target_soc * 100.
            );
        }
        DriverState::Complete => "Awaiting release",
        DriverState::Leaving => "Departing",
        DriverState::LeftAngry => "Unserved",
    };
    format!("{vehicle}  ·  {state}")
}

fn reboot_name(c: &Charger) -> &'static str {
    if c.reboot_action() == kilowatt_tycoon::components::charger::RemoteAction::HardReboot {
        "Hard reboot"
    } else {
        "Soft reboot"
    }
}

// Cart instructions occupy the inspector's fault line. Keep the diagnosis
// visible while the player collects parts and decides whether to pay.
fn cart_guidance(fault: Option<FaultType>, offer: Option<UnitOrder>) -> Option<(String, Color)> {
    let (instruction, color) = match offer? {
        UnitOrder::Restock(part) => (part.missing(), GOLD),
        UnitOrder::BringCart => (
            "Drag the cart here or select Bring cart, then approve the repair.",
            GOLD,
        ),
        UnitOrder::Repair(_) => ("Cart parked. Parts are billed on completion.", MINT),
        _ => return None,
    };
    Some((format!("{}. {instruction}", fault?.display_name()), color))
}

#[cfg(test)]
#[test]
fn parts_instructions_keep_the_current_fault_visible() {
    use kilowatt_tycoon::resources::Spare;

    let bring = Some(UnitOrder::BringCart);
    let (text, _) = cart_guidance(Some(FaultType::GroundFault), bring).unwrap();
    assert!(text.starts_with("Ground Fault.") && text.contains("Bring cart"));
    let empty = Some(UnitOrder::Restock(Spare::Cable));
    let (text, _) = cart_guidance(Some(FaultType::CableDamage), empty).unwrap();
    assert!(text.starts_with("Cable Damage.") && text.contains(Spare::Cable.missing()));
    assert!(cart_guidance(None, bring).is_none());
    assert!(cart_guidance(Some(FaultType::GroundFault), Some(UnitOrder::Guard)).is_none());
}

fn guidance(
    c: &Charger,
    queued: bool,
    hero: Option<&str>,
    rate: TechnicianRate,
    garage: bool,
) -> (String, Color) {
    let hourly = rate.hourly();
    let can_guard = hero.is_some();
    if c.connectors.callout.is_some() {
        return (
            "Technician booked. You can leave this bay and keep managing the station.".into(),
            MINT,
        );
    }
    if c.current_fault.is_none() && c.rack_degraded() {
        let state = fault_text::reduced_power(c);
        let modules = &c.rack.modules[..c.rack_spec().count];
        let next = if garage {
            "Inspect modules in Garage."
        } else if c.cooled_trip() {
            if c.link == LinkState::Offline {
                "Reconnect to reset."
            } else if c.is_disabled || c.isolated {
                "Restore supply to reset."
            } else {
                "Cooled modules can reset."
            }
        } else if modules.iter().any(|m| m.tripped) {
            "Cooling before reset."
        } else if c.rack.filter_due() {
            "Air filter needs service."
        } else if modules.iter().any(|m| m.worn()) {
            "Replace worn modules."
        } else if modules.iter().any(|m| m.limited) {
            "Cooling under load."
        } else {
            "Module in standby."
        };
        return (format!("{state}. {next}"), GOLD);
    }
    let Some(fault) = c.current_fault else {
        let head = super::garage::flow::head(c);
        let task = c.service_task(head);
        return if task == ServiceTask::Filter {
            let current = 100. * c.rack.airflow();
            let free = 100. * c.rack.airflow_after_sweep();
            let message = if !garage {
                if c.customer_blocks_work(None) {
                    format!("{current:.0}% airflow. Service after unplugging.")
                } else {
                    format!("{current:.0}% airflow. A technician can service the filter.")
                }
            } else if c.rack.filter.dirtiest().is_none() && c.rack.filter.embedded > 0. {
                format!("{current:.0}% airflow. A new filter clears the embedded dirt.")
            } else if free.round() > current.round() {
                format!("{current:.0}% airflow. A free sweep restores {free:.0}%.")
            } else {
                format!("{current:.0}% airflow. Check the filter in Garage.")
            };
            (message, if c.rack.filter_due() { GOLD } else { DIM })
        } else if task == ServiceTask::Cable && c.connectors.heads[head].wear() >= LeadWear::URGENT
        {
            (
                format!(
                    "Cable {} is worn. {}",
                    ["A", "B"][head],
                    if garage {
                        "Replace it in Garage."
                    } else {
                        "Replacement requires the solo Garage."
                    }
                ),
                GOLD,
            )
        } else if c.is_disabled {
            ("Charging is disabled.".into(), WARNING)
        } else if c.connectors.heads[c.inspection_head()].flex > 0. {
            let flex = c.connectors.heads[c.inspection_head()].flex;
            (
                format!("Wave motion added {:.1}% cable wear.", 100. * flex),
                DIM,
            )
        } else if c.anti_theft_cable {
            ("Anti-theft cable installed.".into(), MINT)
        } else if can_guard {
            let tip = if garage {
                "A guard stops theft and frees stuck plugs."
            } else {
                "A guard frees stuck plugs."
            };
            (tip.into(), DIM)
        } else {
            ("No faults detected. Standard cable fitted.".into(), DIM)
        };
    };
    if !fault.requires_technician() {
        return software_guidance(c, fault, hero);
    }
    if fault == FaultType::StuckConnector {
        return if queued {
            (
                "A technician will release the latch at the vehicle.".into(),
                GOLD,
            )
        } else {
            (
                format!(
                    "Plug stuck in the vehicle. Hero help is free. Technician ${hourly:.0}/h before coverage."
                ),
                WARNING,
            )
        };
    }
    if garage && !queued && kilowatt_tycoon::systems::garage::eligible(c) {
        return (
            format!(
                "{}. Open Garage to do it yourself or hire a technician.",
                fault.display_name()
            ),
            WARNING,
        );
    }
    let instruction = if queued {
        "Technician booked. Your hero can guard another bay."
    } else if ui::is_action_recommended(Action::Dispatch, c) {
        return (
            format!(
                "{}. Pay only for parts with a hero. Technician ${hourly:.0}/h before coverage.",
                fault.display_name()
            ),
            WARNING,
        );
    } else {
        "Restart the charger remotely."
    };
    (format!("{}. {instruction}", fault.display_name()), GOLD)
}

/// A software fault: what happened to the car, then the restart that
/// clears it. Without a network only the hero can restart it.
fn software_guidance(c: &Charger, fault: FaultType, hero: Option<&str>) -> (String, Color) {
    let action = c.reboot_action();
    let name = reboot_name(c);
    let remaining = c.cooldowns.get(&action).copied().unwrap_or_default();
    let (instruction, color) = if let Some(r) = &c.restart {
        (format!("{}.", fault_text::restart_progress(r)), SKY)
    } else if c.link == LinkState::Offline {
        let step = match hero {
            Some(hero) => format!("Send {hero} to restart it at the cabinet."),
            None => "Reboot when it returns or add an RF booster.".into(),
        };
        (format!("{}. {step}", fault_text::NO_CONNECTION), GOLD)
    } else if remaining > 0. {
        let after = hero.map_or(String::new(), |hero| format!(" Or send {hero}."));
        (
            format!("{name} available in {:.0} s.{after}", remaining.ceil()),
            GOLD,
        )
    } else {
        (format!("{name} to restore service."), GOLD)
    };
    let car = fault_text::car_outcome(c).map_or(String::new(), |car| format!("{car}. "));
    (
        format!("{}. {car}{instruction}", fault.display_name()),
        color,
    )
}

#[cfg(test)]
#[test]
fn software_faults_offer_a_restart_and_never_call_the_fault_offline() {
    use kwt_engine::faults::Restart;
    let mut c = Charger {
        current_fault: Some(FaultType::PaymentError),
        is_charging: true,
        ..default()
    };
    let (text, _) = software_guidance(&c, FaultType::PaymentError, Some("Mallard"));
    assert_eq!(
        text,
        "Payment Error. Car finishing. Soft reboot to restore service."
    );
    c.is_charging = false;
    c.link = LinkState::Offline;
    let (text, _) = software_guidance(&c, FaultType::PaymentError, Some("Mallard"));
    assert_eq!(
        text,
        "Payment Error. No connection. Send Mallard to restart it at the cabinet."
    );
    assert!(!text.contains("offline"));
    c.link = LinkState::Online;
    c.restart = Some(Restart {
        action: kilowatt_tycoon::components::charger::RemoteAction::SoftReboot,
        remaining_secs: 1.4,
        total_secs: 2.,
        clears: true,
        automatic: false,
    });
    let (text, color) = software_guidance(&c, FaultType::PaymentError, None);
    assert_eq!(text, "Payment Error. Restarting... 2 s.");
    assert_eq!(color, SKY);
}

#[allow(clippy::too_many_arguments)]
fn refresh(
    displayed: Option<Res<kilowatt_tycoon::network::Displayed>>,
    orders: Orders,
    patrol: Res<Patrol>,
    profile: Res<PlayerProfile>,
    repairs: super::equipment::Repairs,
    menu: Query<&RadialMenu, With<DockedInspector>>,
    chargers: Query<(
        &Charger,
        &BelongsToSite,
        Option<&kilowatt_tycoon::network::Cabinet>,
        Has<SeveredCable>,
    )>,
    controls: Query<&kwt_engine::control::OutletControl>,
    drivers: Query<&Driver>,
    sites: Res<MultiSiteManager>,
    clock: Res<GameClock>,
    build: Res<BuildState>,
    mode: Res<super::ViewMode>,
    mut fields: Query<(&Field, &mut Text, &mut TextColor, &mut Node), Without<Gauge>>,
    mut bars: Query<(&Gauge, &mut Node)>,
) {
    let Ok(menu) = menu.single() else { return };
    let entity = menu.charger_entity;
    let Ok((c, belongs, cabinet, cut)) = chargers.get(entity) else {
        return;
    };
    let station_status = displayed
        .as_ref()
        .filter(|s| s.0.id == belongs.site_id.0)
        .and_then(|s| s.0.outlets.get(cabinet?.0))
        .and_then(network::status);
    let driver = drivers
        .iter()
        .filter(|d| d.assigned_charger == Some(entity))
        .min_by_key(|d| match d.state {
            DriverState::Charging | DriverState::Complete => 0,
            _ if finished(d) => 2,
            _ => 1,
        });
    let tech = &orders.tech;
    let hero = &orders.hero;
    let name = profile.character.map(|k| k.call_sign());
    let retry = orders.awaiting_approval(entity, c);
    let offer = sites
        .get_site(belongs.site_id)
        .filter(|_| profile.character.is_some())
        .map(|site| patrol.command(entity, c, site, &orders));
    let rate = TechnicianRate::quote(c, profile.character, hero.guards(belongs.site_id, entity));
    let booking = repairs.booking(c);
    let queued = booking.is_some() || tech.is_charger_queued(entity);
    let site = sites.get_site(belongs.site_id);
    let repair = site.and_then(|site| repairs.progress(entity, c, site));
    let covered = site
        .zip(c.grid_position)
        .is_some_and(|(site, (x, y))| site.grid.canopy_at_charger_pad(x, y).is_some());
    for (field, mut text, mut color, mut node) in &mut fields {
        let (value, tint) = match field {
            Field::Name => (
                c.id.strip_prefix("chg_")
                    .filter(|n| c.name == format!("Charger {}", n.trim_start_matches('0')))
                    .map_or_else(|| c.name.clone(), |n| format!("Charger {n}")),
                PAPER,
            ),
            Field::Spec => {
                let ad = if c.video_ad_enabled { "  +  Ads" } else { "" };
                if let Some(detail) = mode.detail
                    && detail.unit == entity
                    && let super::management::View::Cable {
                        side,
                        length,
                        moving,
                    } = detail.view
                {
                    let head = if c.lead_count() == 1 {
                        ""
                    } else if side > 0. {
                        " A"
                    } else {
                        " B"
                    };
                    let state = if !moving {
                        "Stowed"
                    } else if c.connectors.engaged.is_some() {
                        "Connected"
                    } else {
                        "In hand"
                    };
                    (
                        format!(
                            "{}{}  ·  {length:.2} m  ·  {state}",
                            c.lead_set()
                                .standard(usize::from(c.lead_count() > 1 && side < 0.))
                                .name(),
                            head
                        ),
                        MINT,
                    )
                } else if let Some(limit) = controls.get(entity).ok().and_then(|c| c.ceiling_kw) {
                    (
                        format!(
                            "{}  ·  {} kW  ·  Limit {} kW",
                            c.charger_type.display_name(),
                            power(c.rated_power_kw),
                            power(limit)
                        ),
                        GOLD,
                    )
                } else {
                    (
                        format!(
                            "{}  ·  {} kW  ·  {}{ad}",
                            c.charger_type.display_name(),
                            power(c.rated_power_kw),
                            c.tier.display_name()
                        ),
                        DIM,
                    )
                }
            }
            Field::Status if repair.is_some() && hero.restarting() => {
                ("Restarting at cabinet".into(), SKY)
            }
            Field::Status if repair.is_some() => ("Repair in progress".into(), GOLD),
            Field::Status if c.connectors.jammed => ("Plug locked".into(), GOLD),
            Field::Status if let Some(r) = &c.restart => (fault_text::restart_progress(r), SKY),
            Field::Status
                if matches!(
                    c.current_fault,
                    Some(FaultType::CableDamage | FaultType::CableTheft)
                ) && let Some(alert) = Condition::alert(c, cut) =>
            {
                alert
            }
            // A lost link is not a fault. Name both when they coincide.
            Field::Status if c.link == LinkState::Offline => match c.current_fault {
                Some(fault) if c.fault_discovered || c.fault_is_detected => (
                    format!("{} · {}", fault.display_name(), fault_text::NO_CONNECTION),
                    GOLD,
                ),
                _ if sites
                    .get_site(belongs.site_id)
                    .is_some_and(|s| s.rf_environment.internet_down) =>
                {
                    ("Site internet down".into(), SKY)
                }
                _ => ("Wi-Fi lost".into(), SKY),
            },
            Field::Status if let Some((label, color)) = station_status => (label.into(), color),
            Field::Status if c.reserved_for_service() && c.can_accept_driver() => {
                ("Held for service".into(), GOLD)
            }
            Field::Status
                if matches!(c.state(), ChargerState::Available | ChargerState::Warning)
                    && c.current_fault.is_none()
                    && let Some(alert) = Condition::alert(c, cut) =>
            {
                alert
            }
            Field::Status => (
                c.state().display_name().to_string(),
                match c.state() {
                    ChargerState::Available | ChargerState::Charging => MINT,
                    ChargerState::Warning => GOLD,
                    ChargerState::Offline => WARNING,
                    ChargerState::Disabled => DIM,
                },
            ),
            Field::Power if let Some(value) = repair => (
                format!("{}%", super::equipment::repair_percent(value)),
                MINT,
            ),
            Field::Power => (
                format!(
                    "{} / {} kW",
                    power(c.current_power_kw),
                    power(c.rated_power_kw)
                ),
                PAPER,
            ),
            Field::Health => (format!("Cabinet health  {:.0}%", c.health * 100.), DIM),
            Field::Reliability if c.rack_spec().count > 0 => {
                let spec = c.rack_spec();
                let label = if c.rack_degraded() {
                    format!(
                        "{:.1} of {:.1} kW",
                        c.conversion().capacity_kw,
                        spec.nominal_kw()
                    )
                } else if c.flow.output_kw > 0. {
                    format!(
                        "Loss  {:.1} kW",
                        (c.flow.input_kw - c.flow.output_kw).max(0.)
                    )
                } else {
                    format!("Modules  {}/{}", c.rack.online(spec.count), spec.count)
                };
                (label, if c.rack_degraded() { GOLD } else { DIM })
            }
            Field::Reliability => (format!("Reliability  {:.0}%", c.reliability * 100.), DIM),
            Field::Coverage => {
                let display = if covered {
                    Display::Flex
                } else {
                    Display::None
                };
                if node.display != display {
                    node.display = display;
                }
                if !covered {
                    continue;
                }
                let reduction = (1. - PHOTOVOLTAIC_CANOPY_FAULT_MULTIPLIER) * 100.;
                (
                    format!(
                        "PV canopy {PHOTOVOLTAIC_CANOPY_KW_PER_CHARGER} kW peak  ·  −{reduction:.0}% random faults"
                    ),
                    MINT,
                )
            }
            Field::Garage => {
                if let Some((max, _)) = booking {
                    (format!("View job   ·   Up to ${max:.2}   [J]"), MINT)
                } else if queued {
                    ("Garage   ·   Technician assigned".into(), DIM)
                } else if !kilowatt_tycoon::systems::garage::eligible(c) {
                    ("Garage   ·   Resolve current fault first".into(), DIM)
                } else if c.connectors.after_visit.is_some() {
                    ("Garage   ·   View reservation    [J]".into(), GOLD)
                } else if c.is_charging
                    || c.connectors.engaged.is_some()
                    || driver.is_some_and(|d| d.reserves_bay(false))
                {
                    ("Garage   ·   Plan service    [J]".into(), GOLD)
                } else if c.current_fault.is_some() {
                    ("Garage   ·   Repair on site    [J]".into(), GOLD)
                } else if c.service_task(super::garage::flow::head(c)) == ServiceTask::Filter {
                    (
                        "Garage   ·   Air filter    [J]".into(),
                        if c.rack.filter_due() { GOLD } else { MINT },
                    )
                } else if c.service_task(super::garage::flow::head(c)) == ServiceTask::Power {
                    ("Garage   ·   Restore power    [J]".into(), GOLD)
                } else {
                    ("Garage   ·   Customize & service    [J]".into(), MINT)
                }
            }
            Field::SessionTitle => (
                if c.connectors.jammed {
                    "DRIVER NEEDS HELP"
                } else if driver.is_some_and(finished) {
                    "LAST SESSION"
                } else {
                    "LIVE SESSION"
                }
                .into(),
                DIM,
            ),
            Field::Driver => (
                driver.map_or_else(|| "No vehicle connected".to_string(), session),
                if driver.is_some() { PAPER } else { DIM },
            ),
            Field::Progress => (
                driver.map_or_else(String::new, |d| {
                    if finished(d) {
                        format!("{:.1} kWh delivered", d.charge_received_kwh)
                    } else {
                        format!(
                            "{:.1}/{:.1} kWh · {:.0} kWh pack · {:.0} kW",
                            d.charge_received_kwh,
                            d.charge_needed_kwh,
                            d.battery().capacity_kwh,
                            d.battery().acceptance_kw(c.charger_type)
                        )
                    }
                }),
                MINT,
            ),
            Field::Rate if let Some(idle) = c.idle.filter(|i| i.end.is_none()) => {
                let total = idle.amount(f64::from(clock.total_game_time));
                (
                    format!("Idle fee  ·  ${:.2}/min  ·  ${total:.2}", idle.per_minute),
                    GOLD,
                )
            }
            Field::Rate => {
                let rate = sites
                    .get_site(belongs.site_id)
                    .map(|site| {
                        let pricing = &site.service_strategy.pricing;
                        let price = site.customer_price(clock.game_time);
                        let rate_label = if driver.is_some_and(finished) {
                            "Current rate"
                        } else {
                            pricing.mode.display_name()
                        };
                        format!("{rate_label}  ·  ${price:.2}/kWh")
                    })
                    .unwrap_or_default();
                (rate, GOLD)
            }
            Field::Today => (format!("{:.1} kWh", c.energy_delivered_kwh_today), PAPER),
            Field::Lifetime => (format!("{:.1} kWh", c.total_energy_delivered_kwh), PAPER),
            Field::Sessions => (c.session_count.to_string(), PAPER),
            Field::Revenue => (format!("${:.2}", c.total_revenue), MINT),
            Field::Tech if queued && !build.is_open && !matches!(booking, Some((_, true))) => {
                ("Booked for opening".into(), GOLD)
            }
            Field::Tech if tech.active_charger() == Some(entity) => (tech.eta_string(), GOLD),
            Field::Tech if matches!(booking, Some((_, true))) => {
                ("Booked after visit".into(), GOLD)
            }
            Field::Tech if queued => ("Service queued".to_string(), GOLD),
            Field::Tech
                if c.current_fault
                    .is_some_and(|fault| fault.requires_technician()) =>
            {
                let status = if tech.is_available() {
                    "Available"
                } else {
                    "Busy"
                };
                (
                    format!("{status} · ${:.0}/h", rate.hourly()),
                    if tech.is_available() { MINT } else { DIM },
                )
            }
            Field::Tech if tech.is_available() => (tech.eta_string(), MINT),
            Field::Tech => ("Busy on another job".to_string(), DIM),
            Field::Guidance
                if retry
                    && let Some(s) = displayed.as_ref()
                    && let Some(index) = cabinet
                    && let Some(incident) = s.0.incidents[index.0]
                    && let Some(visit) =
                        s.0.property
                            .return_visits
                            .iter()
                            .find(|v| v.incident == incident) =>
            {
                (
                    format!(
                        "Send again? About ${:.2} for labor. Parts already paid.",
                        visit.estimated_cents as f64 / 100.
                    ),
                    WARNING,
                )
            }
            Field::Guidance if retry && let Some(fault) = c.current_fault => (
                format!(
                    "{}. Technician could not finish. Send again? Nothing is charged until you approve.",
                    fault.display_name()
                ),
                WARNING,
            ),
            Field::Guidance
                if c.current_fault.is_none()
                    && (c.rack_degraded()
                        || c.rack.filter_due()
                        || c.connectors.callout.is_some()) =>
            {
                guidance(c, queued, name, rate, !mode.connected)
            }
            Field::Guidance
                if c.current_fault.is_none()
                    && !c.is_disabled
                    && !c.isolated
                    && !c.connectors.jammed
                    && !queued
                    && c.restart.is_none()
                    && let Some(site) = sites.get_site(belongs.site_id)
                    && let Some(tip) = ui::connection_advice(site, c.link) =>
            {
                (tip, SKY)
            }
            Field::Guidance if let Some(note) = cart_guidance(c.current_fault, offer) => note,
            Field::Guidance if let Some(UnitOrder::Short { price, .. }) = offer => {
                let fault = c.current_fault.unwrap().display_name();
                let hint = if build.is_open {
                    "Retry when funded."
                } else {
                    "Start day to earn more."
                };
                (
                    format!(
                        "{fault}. Parts ${price:.0}. {hint} Tech ${:.0}/h plus parts.",
                        rate.hourly()
                    ),
                    WARNING,
                )
            }
            Field::Guidance if queued && !build.is_open && !matches!(booking, Some((_, true))) => {
                ("Start day to send the technician.".into(), GOLD)
            }
            Field::Guidance if booking.is_some() => {
                guidance(c, queued, None, rate, !mode.connected)
            }
            Field::Guidance if hero.guards(belongs.site_id, entity) => match hero.activity {
                HeroActivity::Preparing => ("Connecting the tester to the panel".into(), GOLD),
                HeroActivity::Repairing if hero.restarting() => (
                    format!(
                        "Restarting the cabinet   {:.0}%   ·   Free",
                        100. * hero.progress()
                    ),
                    SKY,
                ),
                HeroActivity::Repairing if hero.releasing_connector() => (
                    format!(
                        "Freeing the connector   {:.0}%   ·   No parts required",
                        100. * hero.progress()
                    ),
                    MINT,
                ),
                HeroActivity::Repairing => (
                    format!("Parts   ${:.0}   ·   Paid on completion", hero.cost),
                    MINT,
                ),
                HeroActivity::Waiting if c.connectors.jammed && queued => {
                    ("The technician is handling this plug.".into(), GOLD)
                }
                HeroActivity::Waiting if c.connectors.jammed => {
                    ("Going to the plug on the vehicle.".into(), GOLD)
                }
                HeroActivity::Waiting => ("Waiting for access to the connector.".into(), GOLD),
                HeroActivity::NeedsFunds => ("Insufficient funds for parts.".into(), WARNING),
                _ if c.current_fault.is_none() => {
                    let tip = if mode.connected {
                        "On guard. Your hero will free stuck plugs."
                    } else {
                        "Your hero stops theft and hacking here and frees stuck plugs."
                    };
                    (tip.into(), MINT)
                }
                _ => guidance(c, queued, None, rate, !mode.connected),
            },
            Field::Guidance => guidance(c, queued, name, rate, !mode.connected),
        };
        text.set_if_neq(Text::new(value));
        color.set_if_neq(TextColor(tint));
    }
    for (gauge, mut node) in &mut bars {
        let value = match gauge {
            Gauge::Power if let Some(value) = repair => value,
            Gauge::Power if c.rated_power_kw > 0. => c.current_power_kw / c.rated_power_kw,
            Gauge::Power => 0.,
            Gauge::Charge => driver.map_or(0., progress),
        };
        let width = percent(100. * value.clamp(0., 1.));
        if node.width != width {
            node.width = width;
        }
    }
}

fn action_text(
    action: Action,
    c: &Charger,
    queued: bool,
    open: bool,
    garage: bool,
    retry: bool,
) -> String {
    match action {
        Action::Reboot if let Some(r) = &c.restart => fault_text::restart_progress(r),
        Action::Reboot
            if c.current_fault.is_some_and(|f| !f.requires_technician())
                && c.is_on_cooldown(c.reboot_action()) =>
        {
            "Cooling down".into()
        }
        Action::Reboot if c.link == LinkState::Offline => "No connection".into(),
        Action::Reboot => reboot_name(c).into(),
        Action::HeroRestart => "Restart on site".into(),
        Action::Rack(offer) => fault_text::rack_label(offer),
        Action::Dispatch if retry => "Send again".into(),
        Action::Dispatch if queued && !open => "Booked".into(),
        Action::Dispatch if queued => "Dispatched".into(),
        Action::Dispatch
            if garage
                && c.current_fault.is_some()
                && kilowatt_tycoon::systems::garage::eligible(c) =>
        {
            "Tech quote".into()
        }
        Action::Dispatch if !open => "Book tech".into(),
        Action::Dispatch => "Dispatch tech".into(),
        Action::UpgradeAntiTheft if c.anti_theft_cable => format!(
            "Sell anti-theft cable     +{}",
            ui::whole_dollars(c.anti_theft_cable_refund() as f32)
        ),
        Action::UpgradeAntiTheft => format!(
            "Install anti-theft cable     {}",
            ui::whole_dollars(c.anti_theft_cable_price() as f32)
        ),
    }
}

#[allow(clippy::type_complexity)]
fn style_buttons(
    (sites, session): (
        Res<MultiSiteManager>,
        Option<Res<kilowatt_tycoon::network::Session>>,
    ),
    (orders, patrol, profile, repairs): (
        Orders,
        Res<Patrol>,
        Res<PlayerProfile>,
        super::equipment::Repairs,
    ),
    menu: Query<&RadialMenu, With<DockedInspector>>,
    chargers: Query<&Charger>,
    (build, mode, scale): (Res<BuildState>, Res<super::ViewMode>, Res<UiScale>),
    mut buttons: Query<
        (
            &Interaction,
            &Children,
            Option<&Command>,
            Has<super::garage::Open>,
            Option<&mut RadialMenuButton>,
            Option<&ui::ButtonPressFlash>,
            Has<super::host::Order>,
            &mut BackgroundColor,
            &mut BorderColor,
            &mut Node,
        ),
        With<InspectorButton>,
    >,
    (mut labels, mut icons): (
        Query<(&mut Text, &mut TextColor)>,
        Query<(&ButtonIcon, &mut Node, &mut ImageNode), Without<InspectorButton>>,
    ),
) {
    let Ok(menu) = menu.single() else { return };
    let entity = menu.charger_entity;
    let Ok(c) = chargers.get(entity) else { return };
    let tech = &orders.tech;
    let restricted = ui::station_restriction(session.as_deref()).is_some();
    let rack = session
        .as_deref()
        .and_then(|s| s.rack_offer(c.grid_position));
    let helping = mode.connected
        && c.connectors.jammed
        && (patrol.walking_to(entity)
            || sites
                .active_site()
                .is_some_and(|site| orders.hero.guards(site.id, entity)));
    let offer = sites
        .active_site()
        .zip(profile.character)
        .map(|(s, k)| (patrol.command(entity, c, s, &orders), k));
    // Without a network the hero's restart replaces the remote one.
    let stranded = c.link == LinkState::Offline
        && profile.character.is_some()
        && kilowatt_tycoon::resources::HeroAssignment::can_restart(c);
    for (
        interaction,
        children,
        command,
        garage,
        mut action,
        flash,
        order,
        mut bg,
        mut border,
        mut node,
    ) in &mut buttons
    {
        if let Some(button) = action.as_deref_mut()
            && matches!(button.action, Action::Rack(_) | Action::Dispatch)
            && *interaction != Interaction::Pressed
        {
            button.action = rack.map_or(Action::Dispatch, Action::Rack);
        }
        let action = action.as_deref();
        if let Some(button) = action
            && button.action == Action::Reboot
        {
            let display = if stranded || rack.is_some() {
                Display::None
            } else {
                Display::Flex
            };
            if node.display != display {
                node.display = display;
            }
        }
        let active = mode
            .detail
            .is_some_and(|d| d.unit == entity && Some(d.view.button()) == command.copied());
        let view_label = command.and_then(|cmd| cmd.view_label(active, scale.0 < SHORTCUT_SCALE));
        let mut face = ButtonFace::STANDARD;
        let mut tint = PAPER;
        if restricted && (action.is_some() || order) {
            face = ButtonFace::Disabled;
            tint = MUTED;
        } else if let Some(button) = action {
            if (button.action == Action::Dispatch && helping)
                || !ui::is_action_enabled(button.action, c, entity, tech, Some(&orders.game))
            {
                face = ButtonFace::Disabled;
                tint = MUTED;
            } else if ui::is_action_recommended(button.action, c) {
                face = ButtonFace::PRIMARY;
                tint = INK;
            } else if button.action == Action::UpgradeAntiTheft {
                tint = if c.anti_theft_cable { PAPER } else { MINT };
            }
        } else if garage {
            // A booked job still opens its progress card.
            face = if repairs.booking(c).is_some()
                || (!tech.is_charger_queued(entity)
                    && kilowatt_tycoon::systems::garage::eligible(c))
            {
                ButtonFace::SERVICE
            } else {
                ButtonFace::Disabled
            };
        } else if order {
            if offer.is_some_and(|(cmd, _)| {
                !matches!(cmd, UnitOrder::Short { .. } | UnitOrder::TechnicianAssigned)
            }) {
                face = ButtonFace::SERVICE;
                tint = MINT;
            } else {
                face = ButtonFace::Disabled;
                tint = if offer.is_some() { GOLD } else { MUTED };
            }
        } else if view_label.is_some() {
            if active {
                face = ButtonFace::SELECTED;
                tint = INK;
            } else {
                face = ButtonFace::new(Color::srgb_u8(31, 83, 122), Color::srgb_u8(121, 196, 243));
            }
        }
        let disabled = matches!(face, ButtonFace::Disabled);
        let (fill, mut edge) = face.paint(*interaction);
        if flash.is_some() && !disabled {
            edge = BorderColor::all(WARNING);
        }
        bg.set_if_neq(fill);
        border.set_if_neq(edge);
        for child in children.iter() {
            if let Ok((icon, mut node, mut image)) = icons.get_mut(child) {
                let show = match icon {
                    ButtonIcon::Lock => disabled,
                    ButtonIcon::Wrench => !disabled,
                    ButtonIcon::Focus | ButtonIcon::Meter | ButtonIcon::Cable => {
                        if image.color != tint {
                            image.color = tint;
                        }
                        true
                    }
                };
                let display = if show { Display::Flex } else { Display::None };
                if node.display != display {
                    node.display = display;
                }
            }
            if let Ok((mut text, mut color)) = labels.get_mut(child) {
                if order {
                    let title = offer
                        .map(|(cmd, k)| cmd.title(k))
                        .unwrap_or_else(|| "No hero selected".to_string());
                    text.set_if_neq(Text::new(title));
                } else if let Some(button) = action {
                    let title = if button.action == Action::Dispatch && helping {
                        "Operator helping".into()
                    } else {
                        action_text(
                            button.action,
                            c,
                            tech.is_charger_queued(entity),
                            build.is_open,
                            !mode.connected,
                            orders.awaiting_approval(entity, c),
                        )
                    };
                    text.set_if_neq(Text::new(title));
                } else if let Some(title) = view_label {
                    text.set_if_neq(Text::new(title));
                }
                // Live connector, Garage and network fields own their status colors.
                if command.is_some() || order || action.is_some() {
                    color.set_if_neq(TextColor(tint));
                }
            }
        }
    }
}

#[cfg(all(test, not(target_arch = "wasm32")))]
#[test]
fn compact_charger_views_drop_shortcuts_but_keep_the_return_action() {
    for (command, title, key) in [
        (Command::Focus, "Focus", 'Z'),
        (Command::Meter, "Meter", 'M'),
        (Command::Cable, "Cable", 'K'),
    ] {
        assert_eq!(command.view_label(false, true), Some(title));
        assert_eq!(
            command.view_label(false, false).unwrap(),
            format!("{title} [{key}]")
        );
        if command != Command::Focus {
            assert_eq!(command.view_label(true, true), Some("Back"));
            assert_eq!(
                command.view_label(true, false).unwrap(),
                format!("Back [{key}]")
            );
        }
    }
}

#[cfg(all(test, not(target_arch = "wasm32")))]
#[test]
fn the_inspector_unlocks_cable_protection_when_the_price_becomes_affordable() {
    use kilowatt_tycoon::resources::{
        GameState, HeroAssignment, RepairRequestRegistry, TechnicianApproach, TechnicianState,
    };

    let mut app = App::new();
    crate::live::register_assets(&mut app);
    app.add_plugins((MinimalPlugins, AssetPlugin::default()))
        .init_asset::<Image>()
        .init_asset::<Font>()
        .init_resource::<BuildState>()
        .init_resource::<GameState>()
        .init_resource::<HeroAssignment>()
        .init_resource::<MultiSiteManager>()
        .init_resource::<Patrol>()
        .init_resource::<PlayerProfile>()
        .init_resource::<RepairRequestRegistry>()
        .init_resource::<TechnicianApproach>()
        .init_resource::<TechnicianState>()
        .init_resource::<super::ViewMode>()
        .init_resource::<UiScale>()
        .add_systems(Update, (mount, sections, style_buttons).chain());
    let unit = Charger::default();
    let price = unit.anti_theft_cable_price();
    let charger_entity = app.world_mut().spawn(unit).id();
    app.world_mut()
        .spawn((RadialMenu { charger_entity }, DockedInspector));
    app.update();
    let world = app.world_mut();
    for (section, node) in world.query::<(&Section, &Node)>().iter(world) {
        assert_eq!(
            node.display == Display::Flex,
            matches!(section, Section::Live | Section::Session)
        );
    }
    *world
        .query_filtered::<&mut Interaction, With<Details>>()
        .single_mut(world)
        .unwrap() = Interaction::Pressed;
    for (balance, locked) in [(price - 1, true), (price, false), (0, true)] {
        app.world_mut()
            .resource_mut::<GameState>()
            .reset_with_cash(balance as f32);
        app.update();
        let world = app.world_mut();
        for (section, node) in world.query::<(&Section, &Node)>().iter(world) {
            assert_eq!(
                node.display == Display::Flex,
                matches!(section, Section::Details)
            );
        }
        let (_, children, edge) = world
            .query::<(&RadialMenuButton, &Children, &BorderColor)>()
            .iter(world)
            .find(|(button, ..)| button.action == Action::UpgradeAntiTheft)
            .unwrap();
        let lock = children
            .iter()
            .find(|&id| matches!(world.get::<ButtonIcon>(id), Some(ButtonIcon::Lock)))
            .unwrap();
        assert_eq!(
            world.get::<Node>(lock).unwrap().display == Display::Flex,
            locked
        );
        assert_eq!(edge.top == edge.bottom, locked);
        assert_eq!(world.resource::<GameState>().cash, balance as f32);
    }
}

#[cfg(all(test, not(target_arch = "wasm32")))]
#[test]
fn the_dock_tracks_the_installed_buttons_faults_and_refits_without_reopening() {
    use super::workshop::Open;
    use kilowatt_tycoon::components::{ConnectorStandard::*, LeadSet};

    let mut app = App::new();
    crate::live::register_assets(&mut app);
    app.add_plugins((MinimalPlugins, AssetPlugin::default()))
        .init_asset::<Image>()
        .init_asset::<Font>()
        .init_resource::<UiScale>()
        .init_resource::<kilowatt_tycoon::resources::TechnicianState>()
        .add_systems(Update, (mount, sections, connectors).chain());
    let mut unit = Charger {
        leads: Some(LeadSet::dual(Ccs1, Nacs)),
        current_fault: Some(FaultType::CableDamage),
        fault_is_detected: true,
        ..default()
    };
    unit.connectors.damaged_head = Some(1);
    unit.connectors.heads[0].latch = LeadWear::WORN;
    let charger_entity = app.world_mut().spawn((unit, SeveredCable)).id();
    app.world_mut()
        .spawn((RadialMenu { charger_entity }, DockedInspector));
    let buttons = |app: &mut App| {
        app.update();
        let world = app.world_mut();
        let mut readings = world
            .query::<(&Open, &Node, &BackgroundColor, &Children)>()
            .iter(world)
            .filter(|(_, node, ..)| node.display != Display::None)
            .map(|(open, _, bg, children)| {
                let plug = children
                    .iter()
                    .find_map(|id| world.get::<Plug>(id))
                    .unwrap();
                let text = children
                    .iter()
                    .find_map(|id| world.get::<Text>(id))
                    .unwrap();
                (open.0, plug.0, text.0.clone(), *bg)
            })
            .collect::<Vec<_>>();
        readings.sort_by_key(|r| r.0);
        readings
    };
    let first = buttons(&mut app);
    assert_eq!(first.len(), 2);
    assert_eq!(first[0].1, Ccs1);
    assert_eq!(first[0].2, "Inspect CCS1 A\nWorn · 55%");
    assert_eq!(first[1].1, Nacs);
    assert_eq!(first[1].2, "Inspect NACS B [I]\nCut");
    assert_eq!(first[1].3, ButtonFace::DANGER.paint(Interaction::None).0);
    assert_ne!(first[0].3, first[1].3);

    let session_visible = |world: &mut World| {
        world
            .query::<(&Section, &Node)>()
            .iter(world)
            .any(|(s, node)| matches!(s, Section::Session) && node.display != Display::None)
    };
    assert!(!session_visible(app.world_mut()));
    app.world_mut().resource_mut::<UiScale>().0 = 390. / 900.;
    let driver = app
        .world_mut()
        .spawn(Driver {
            assigned_charger: Some(charger_entity),
            ..default()
        })
        .id();
    assert_eq!(buttons(&mut app)[1].2, "Inspect NACS B\nCut");
    assert!(session_visible(app.world_mut()));

    app.world_mut().despawn(driver);
    app.world_mut().resource_mut::<UiScale>().0 = 1.;
    let mut unit = app.world_mut().get_mut::<Charger>(charger_entity).unwrap();
    unit.leads = Some(LeadSet::single(Nacs));
    unit.current_fault = None;
    unit.connectors.damaged_head = None;
    unit.connectors.heads = default();
    app.world_mut()
        .entity_mut(charger_entity)
        .remove::<SeveredCable>();
    let single = buttons(&mut app);
    assert!(session_visible(app.world_mut()));
    assert_eq!(single.len(), 1);
    assert_eq!(single[0].1, Nacs);
    assert_eq!(single[0].2, "Inspect NACS [I]\n0% wear");
    assert_eq!(single[0].3, ButtonFace::STANDARD.paint(Interaction::None).0);
}
