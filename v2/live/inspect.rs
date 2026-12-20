//! Docked presentation of the game's existing charger menu. No local
//! selection, transactions, dispatch queue or action observers.
use bevy::{
    prelude::*,
    ui::{FocusPolicy, UiSystems},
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
    ui::{self, DockedInspector, RadialMenu, RadialMenuAction as Action, RadialMenuButton},
};

use super::host::{Orders, Patrol, UnitOrder};
use kwt_engine::rf::LinkState;
mod network;

pub(super) const INK: Color = Color::srgb_u8(13, 22, 34);
pub(super) const PANEL: Color = Color::srgb_u8(19, 31, 47);
pub(super) const TILE: Color = Color::srgb_u8(28, 44, 63);
pub(super) const BUTTON: Color = Color::srgb_u8(37, 55, 76);
pub(super) const LINE: Color = Color::srgb_u8(51, 70, 93);
pub(super) const PAPER: Color = Color::srgb_u8(239, 246, 254);
pub(super) const DIM: Color = Color::srgb_u8(171, 190, 211);
pub(super) const MUTED: Color = Color::srgb_u8(130, 147, 168);
pub(super) const GOLD: Color = Color::srgb_u8(255, 196, 66);
pub(super) const MINT: Color = Color::srgb_u8(108, 227, 178);
pub(super) const WARNING: Color = Color::srgb_u8(255, 131, 115);

#[derive(Component, Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Command {
    Close,
    Focus,
    Meter,
    Cable,
    Previous,
    Next,
}

#[derive(Component)]
struct InspectorButton;

#[derive(Component, Clone, Copy, Debug)]
enum Field {
    Name,
    Spec,
    Status,
    Power,
    Health,
    Reliability,
    Coverage,
    Connector,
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
        (mount, visibility, refresh, style_buttons)
            .chain()
            .after(super::lens_controls)
            .before(UiSystems::Prepare),
    );
}

// Remember the selected charger for Manage → Garage. Hide its controls
// while the player chooses an action or uses the camera in the same corner.
fn visibility(mode: Res<super::ViewMode>, mut inspectors: Query<&mut Node, With<DockedInspector>>) {
    let display = if mode.manage || mode.view_controls {
        Display::None
    } else {
        Display::Flex
    };
    for mut node in &mut inspectors {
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
            border: UiRect::all(px(1.)),
            ..default()
        },
        BackgroundColor(BUTTON),
        BorderColor::all(LINE),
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
                    bottom: px(68.),
                    width: px(352.),
                    max_height: px(703.),
                    padding: UiRect::axes(px(16.), px(14.)),
                    border: UiRect::all(px(1.)),
                    overflow: Overflow::scroll_y(),
                    justify_content: JustifyContent::SpaceBetween,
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
                            Node {
                                border_radius: BorderRadius::all(px(11.)),
                                width: px(44.),
                                height: px(44.),
                                padding: UiRect::all(px(7.)),
                                ..default()
                            },
                            BackgroundColor(GOLD.with_alpha(0.11)),
                        ))
                        .with_child((
                            ImageNode {
                                color: GOLD,
                                ..ImageNode::new(assets.load("kw://v2/art/icons/zap.png"))
                            },
                            Node {
                                width: px(30.),
                                height: px(30.),
                                ..default()
                            },
                            Pickable::IGNORE,
                        ));
                    title
                        .spawn(Node {
                            flex_grow: 1.,
                            ..column(2.)
                        })
                        .with_children(|id| {
                            id.spawn(field(font, Field::Name, 23.));
                            id.spawn(field(font, Field::Spec, 13.));
                        });
                    title
                        .spawn((
                            button(false, 32.),
                            Command::Close,
                            Name::new("Close inspector"),
                        ))
                        .with_child(label(font, "×", 23., PAPER));
                });
                panel.spawn(row()).with_children(|nav| {
                    for (command, text, name) in [
                        (Command::Previous, "‹", "Previous charger"),
                        (Command::Focus, "Focus [Z]", "Focus charger"),
                        (Command::Meter, "Meter [M]", "Meter view"),
                        (Command::Cable, "Cable [K]", "Cable view"),
                        (Command::Next, "›", "Next charger"),
                    ] {
                        let arrow = matches!(command, Command::Previous | Command::Next);
                        nav.spawn((button(!arrow, 35.), command, Name::new(name)))
                            .with_child(label(font, text, if arrow { 24. } else { 13. }, PAPER));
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
                    power
                        .spawn((
                            Button,
                            InspectorButton,
                            BackgroundColor(BUTTON),
                            BorderColor::all(LINE),
                            super::workshop::Open,
                            Name::new("Inspect connector"),
                            Node {
                                border_radius: BorderRadius::all(px(7.)),
                                width: percent(100.),
                                height: px(34.),
                                flex_shrink: 0.,
                                border: UiRect::all(px(1.)),
                                justify_content: JustifyContent::Center,
                                align_items: AlignItems::Center,
                                ..default()
                            },
                        ))
                        .with_child(field(font, Field::Connector, 14.));
                });
                if session.is_none() {
                    panel
                        .spawn((
                            Button,
                            super::garage::Open,
                            Name::new("Garage · work on site"),
                            Node {
                                border_radius: BorderRadius::all(px(8.)),
                                width: percent(100.),
                                height: px(42.),
                                flex_shrink: 0.,
                                align_items: AlignItems::Center,
                                justify_content: JustifyContent::Center,
                                column_gap: px(8.),
                                ..default()
                            },
                            BackgroundColor(Color::srgb_u8(23, 71, 69)),
                        ))
                        .with_children(|r| {
                            r.spawn((
                                ImageNode {
                                    color: MINT,
                                    ..ImageNode::new(assets.load("kw://v2/art/icons/wrench.png"))
                                },
                                Node {
                                    width: px(19.),
                                    height: px(19.),
                                    ..default()
                                },
                                Pickable::IGNORE,
                            ));
                            r.spawn(field(font, Field::Garage, 15.));
                        });
                }
                panel.spawn(column(9.)).with_children(|session| {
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
                panel.spawn(column(7.)).with_children(|service| {
                    service.spawn(row()).with_children(|r| {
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
                        .with_child((label(font, "", 15., MINT), Name::new("Inspector/Hero")));
                    });
                    service.spawn(row()).with_children(|r| {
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
                            .with_child(label(font, "", 14., PAPER));
                        }
                    });
                    if session.is_none() {
                        service.spawn(row()).with_children(|r| {
                            r.spawn((
                                button(true, 42.),
                                RadialMenuButton {
                                    action: Action::UpgradeAntiTheft,
                                },
                                Name::new("Cable protection"),
                            ))
                            .with_child(label(font, "", 15., PAPER));
                        });
                    }
                });
                panel.spawn(card()).with_children(|usage| {
                    reading(usage, font, "Sessions", Field::Sessions);
                    reading(usage, font, "Energy today", Field::Today);
                    reading(usage, font, "Lifetime energy", Field::Lifetime);
                    reading(usage, font, "Charging revenue", Field::Revenue);
                });
            });
    }
}

pub(super) fn power(kw: f32) -> String {
    format!("{kw:.1}").trim_end_matches(".0").to_owned()
}

/// Keep the live plug in focus during a visit. Once damage is known, the
/// inspector, cable camera and bench should open the lead on the ticket,
/// even when the other lead has accumulated more wear.
pub(super) fn lead(c: &Charger) -> usize {
    if c.connectors.engaged.is_none()
        && c.fault_is_detected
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
    can_guard: bool,
    rate: TechnicianRate,
    garage: bool,
) -> (String, Color) {
    let hourly = rate.hourly();
    if c.connectors.callout.is_some() {
        return (
            "Technician booked. You can leave this bay and keep managing the station.".into(),
            MINT,
        );
    }
    let Some(fault) = c.current_fault else {
        let head = super::garage::flow::head(c);
        let task = c.service_task(head);
        return if task == ServiceTask::Filter {
            let current = 100. * c.rack.airflow();
            let free = 100. * c.rack.airflow_after_sweep();
            let message = if !garage {
                format!("{current:.0}% airflow. Filter service requires the solo Garage.")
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
        } else if c.rack_degraded() {
            let spec = c.rack_spec();
            let i = c
                .rack
                .modules
                .iter()
                .take(spec.count)
                .enumerate()
                .min_by(|(_, a), (_, b)| a.factor().total_cmp(&b.factor()))
                .unwrap()
                .0;
            (
                format!(
                    "P{} · {}. Rack output {:.1} of {:.1} kW.{}",
                    i + 1,
                    c.rack.modules[i].condition(),
                    c.conversion().capacity_kw,
                    spec.nominal_kw(),
                    if garage {
                        " Open Garage to inspect."
                    } else {
                        ""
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
        let action = c.reboot_action();
        let name = reboot_name(c);
        let remaining = c.cooldowns.get(&action).copied().unwrap_or_default();
        let instruction = if c.link == LinkState::Offline {
            "No connection. Reboot when it returns or add an RF booster.".into()
        } else if remaining > 0. {
            format!("{name} available in {:.0} s.", remaining.ceil())
        } else {
            format!("{name} to restore service.")
        };
        return (format!("{}. {instruction}", fault.display_name()), GOLD);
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
    let Ok((c, belongs, cabinet)) = chargers.get(entity) else {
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
            Field::Status if repair.is_some() => ("Repair in progress".into(), GOLD),
            Field::Status if c.connectors.jammed => ("Plug locked".into(), GOLD),
            Field::Status if let Some((label, color)) = station_status => (label.into(), color),
            Field::Status if c.reserved_for_service() && c.can_accept_driver() => {
                ("Held for service".into(), GOLD)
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
            Field::Health => (format!("Health  {:.0}%", c.health * 100.), DIM),
            Field::Reliability if c.rack_spec().count > 0 => {
                let spec = c.rack_spec();
                let label = if c.rack_degraded() {
                    format!("Rack  {:.1} kW", c.conversion().capacity_kw)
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
            Field::Connector => {
                let i = lead(c);
                let wear = c.connectors.heads[i].wear();
                let standard = c.lead_set().standard(i);
                let lead = if c.lead_count() == 2 {
                    [" A", " B"][i]
                } else {
                    ""
                };
                if c.fault_is_detected
                    && let Some(fault @ (FaultType::CableDamage | FaultType::CableTheft)) =
                        c.current_fault
                    && i == c.service_head()
                {
                    let condition = if fault == FaultType::CableTheft {
                        "Missing"
                    } else {
                        c.connectors.heads[i].issue(standard).unwrap_or("Damaged")
                    };
                    (
                        format!(
                            "Inspect {}{lead}    ·    {condition}       [I]",
                            standard.name()
                        ),
                        WARNING,
                    )
                } else {
                    (
                        format!(
                            "Inspect {}{lead}    ·    {}% wear       [I]",
                            standard.name(),
                            LeadWear::display_percent(wear)
                        ),
                        if wear >= LeadWear::URGENT {
                            WARNING
                        } else if wear >= LeadWear::WORN {
                            GOLD
                        } else {
                            MINT
                        },
                    )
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
                guidance(c, queued, false, rate, !mode.connected)
            }
            Field::Guidance if hero.guards(belongs.site_id, entity) => match hero.activity {
                HeroActivity::Preparing => ("Connecting the tester to the panel".into(), GOLD),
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
                _ => guidance(c, queued, false, rate, !mode.connected),
            },
            Field::Guidance => guidance(
                c,
                queued,
                profile.character.is_some(),
                rate,
                !mode.connected,
            ),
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

fn action_text(action: Action, c: &Charger, queued: bool, open: bool, garage: bool) -> String {
    match action {
        Action::Reboot
            if c.current_fault.is_some_and(|f| !f.requires_technician())
                && c.is_on_cooldown(c.reboot_action()) =>
        {
            "Cooling down".into()
        }
        Action::Reboot if c.link == LinkState::Offline => "No connection".into(),
        Action::Reboot => reboot_name(c).into(),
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
    (orders, patrol, profile): (Orders, Res<Patrol>, Res<PlayerProfile>),
    menu: Query<&RadialMenu, With<DockedInspector>>,
    chargers: Query<&Charger>,
    (build, mode): (Res<BuildState>, Res<super::ViewMode>),
    mut buttons: Query<
        (
            &Interaction,
            &Children,
            Option<&Command>,
            Has<super::workshop::Open>,
            Option<&RadialMenuButton>,
            Option<&ui::ButtonPressFlash>,
            Has<super::host::Order>,
            &mut BackgroundColor,
            &mut BorderColor,
        ),
        With<InspectorButton>,
    >,
    mut labels: Query<(&mut Text, &mut TextColor)>,
) {
    let Ok(menu) = menu.single() else { return };
    let entity = menu.charger_entity;
    let Ok(c) = chargers.get(entity) else { return };
    let tech = &orders.tech;
    let restricted = ui::station_restriction(session.as_deref()).is_some();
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
    for (interaction, children, command, open, action, flash, order, mut bg, mut border) in
        &mut buttons
    {
        let active = mode
            .detail
            .is_some_and(|d| d.unit == entity && Some(d.view.button()) == command.copied());
        let mut fill = BUTTON;
        let mut tint = PAPER;
        let mut stroke = LINE;
        let mut enabled = true;
        if let Some(button) = action {
            enabled = !(button.action == Action::Dispatch && helping)
                && ui::is_action_enabled(button.action, c, entity, tech, Some(&orders.game));
            if !enabled {
                fill = INK;
                tint = MUTED;
                stroke = TILE;
            } else if ui::is_action_recommended(button.action, c) {
                fill = GOLD;
                tint = INK;
                stroke = GOLD;
            } else if button.action == Action::UpgradeAntiTheft {
                tint = if c.anti_theft_cable { PAPER } else { MINT };
            }
        } else if order {
            enabled = offer.is_some_and(|(cmd, _)| {
                !matches!(cmd, UnitOrder::Short { .. } | UnitOrder::TechnicianAssigned)
            });
            if enabled {
                fill = Color::srgb_u8(23, 71, 69);
                stroke = Color::srgb_u8(37, 100, 89);
                tint = MINT;
            } else {
                fill = INK;
                stroke = TILE;
                tint = if offer.is_some() { GOLD } else { MUTED };
            }
        } else if command == Some(&Command::Focus) {
            tint = GOLD;
        } else if matches!(command, Some(Command::Meter | Command::Cable)) {
            if active {
                fill = MINT;
                tint = INK;
            } else {
                tint = MINT;
            }
        }
        if restricted && (action.is_some() || order) {
            fill = INK;
            tint = MUTED;
            stroke = TILE;
        } else if flash.is_some() {
            stroke = WARNING;
        } else if enabled && *interaction != Interaction::None {
            fill = fill.mix(
                &PAPER,
                if *interaction == Interaction::Hovered {
                    0.12
                } else {
                    0.22
                },
            );
            stroke = DIM;
        }
        bg.set_if_neq(BackgroundColor(fill));
        border.set_if_neq(BorderColor::all(stroke));
        for child in children.iter() {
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
                        )
                    };
                    text.set_if_neq(Text::new(title));
                } else if let Some(cmd @ (Command::Meter | Command::Cable)) = command {
                    text.set_if_neq(Text::new(match (cmd, active) {
                        (Command::Cable, false) => "Cable [K]",
                        (Command::Cable, true) => "Back [K]",
                        (_, false) => "Meter [M]",
                        (_, true) => "Back [M]",
                    }));
                }
                if !open {
                    color.set_if_neq(TextColor(tint));
                }
            }
        }
    }
}
