//! Docked presentation of the game's existing charger menu. No local
//! selection, transactions, dispatch queue or action observers.
use bevy::{
    prelude::*,
    ui::{FocusPolicy, UiSystems},
};
use kilowatt_tycoon::{
    components::{
        BelongsToSite, Charger, ChargerState, Driver, DriverState, FaultType, LeadWear, VehicleType,
    },
    resources::{
        GameClock, GameState, HeroActivity, HeroAssignment, MultiSiteManager, PlayerProfile,
        TECHNICIAN_HOURLY_RATE, TechnicianState,
    },
    ui::{self, DockedInspector, RadialMenu, RadialMenuAction as Action, RadialMenuButton},
};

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

#[derive(Component, Clone, Copy)]
enum Field {
    Name,
    Spec,
    Status,
    Power,
    Health,
    Reliability,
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
    app.add_systems(
        PostUpdate,
        (mount, refresh, style_buttons)
            .chain()
            .before(UiSystems::Prepare),
    );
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
            padding: UiRect::axes(px(14.), px(12.)),
            ..column(9.)
        },
        BackgroundColor(TILE),
        BorderRadius::all(px(10.)),
    )
}

fn label(font: &Handle<Font>, value: &str, size: f32, color: Color) -> impl Bundle {
    (
        Text::new(value),
        TextFont {
            font: font.clone(),
            font_size: size,
            ..default()
        },
        TextColor(color),
        Pickable::IGNORE,
    )
}

fn field(font: &Handle<Font>, key: Field, size: f32) -> impl Bundle {
    (key, label(font, "", size, PAPER))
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
                width: percent(100.),
                height: px(6.),
                flex_shrink: 0.,
                ..default()
            },
            BackgroundColor(INK),
            BorderRadius::all(px(3.)),
        ))
        .with_child((
            gauge,
            Node {
                width: px(0.),
                height: percent(100.),
                ..default()
            },
            BackgroundColor(color),
            BorderRadius::all(px(3.)),
        ));
}

fn button(grow: bool, height: f32) -> impl Bundle {
    (
        Button,
        InspectorButton,
        Node {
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
        BorderRadius::all(px(7.)),
    )
}

fn mount(
    mut commands: Commands,
    roots: Query<Entity, Added<DockedInspector>>,
    assets: Res<AssetServer>,
) {
    for root in &roots {
        let font = &assets.load("kw://v2/art/Lato-Bold.ttf");
        commands
            .entity(root)
            .insert((
                Node {
                    position_type: PositionType::Absolute,
                    right: px(16.),
                    top: px(112.),
                    bottom: px(68.),
                    width: px(352.),
                    max_height: px(703.),
                    padding: UiRect::all(px(16.)),
                    border: UiRect::all(px(1.)),
                    overflow: Overflow::scroll_y(),
                    justify_content: JustifyContent::SpaceBetween,
                    ..column(9.)
                },
                GlobalZIndex(400),
                Interaction::None,
                FocusPolicy::Block,
                BackgroundColor(PANEL.with_alpha(0.985)),
                BorderRadius::all(px(16.)),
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
                                width: px(44.),
                                height: px(44.),
                                padding: UiRect::all(px(7.)),
                                ..default()
                            },
                            BackgroundColor(GOLD.with_alpha(0.11)),
                            BorderRadius::all(px(11.)),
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
                    power.spawn(row()).with_children(|r| {
                        r.spawn(field(font, Field::Health, 14.));
                        r.spawn(field(font, Field::Reliability, 14.));
                    });
                    power
                        .spawn((
                            Button,
                            InspectorButton,
                            BorderRadius::all(px(7.)),
                            BackgroundColor(BUTTON),
                            BorderColor::all(LINE),
                            super::workshop::Open,
                            Name::new("Inspect connector"),
                            Node {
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
                panel
                    .spawn((
                        Button,
                        super::garage::Open,
                        Name::new("Garage · work on site"),
                        Node {
                            width: percent(100.),
                            height: px(42.),
                            flex_shrink: 0.,
                            align_items: AlignItems::Center,
                            justify_content: JustifyContent::Center,
                            column_gap: px(8.),
                            ..default()
                        },
                        BackgroundColor(Color::srgb_u8(23, 71, 69)),
                        BorderRadius::all(px(8.)),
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
                        .with_child(label(font, "", 15., MINT));
                    });
                    service.spawn(row()).with_children(|r| {
                        for action in [Action::Reboot, Action::Dispatch] {
                            r.spawn((button(true, 38.), RadialMenuButton { action }))
                                .with_child(label(font, "", 14., PAPER));
                        }
                    });
                    service.spawn(row()).with_children(|r| {
                        r.spawn((
                            button(true, 42.),
                            RadialMenuButton {
                                action: Action::UpgradeAntiTheft,
                            },
                        ))
                        .with_child(label(font, "", 15., PAPER));
                    });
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
    let state = match driver.state {
        DriverState::Arriving => "Arriving",
        DriverState::Queued | DriverState::WaitingForCharger => "Waiting",
        DriverState::Frustrated => "Frustrated",
        DriverState::Charging => {
            return format!("{vehicle}  ·  {:.0}%", progress(driver) * 100.);
        }
        DriverState::Complete => "Awaiting release",
        DriverState::Leaving => "Departing",
        DriverState::LeftAngry => "Unserved",
    };
    format!("{vehicle}  ·  {state}")
}

fn guidance(c: &Charger, queued: bool, can_guard: bool) -> (String, Color) {
    let Some(fault) = c.current_fault else {
        return if c.rack_degraded() {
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
                    "P{} · {}. Rack output {:.1} of {:.1} kW. Open Garage to inspect.",
                    i + 1,
                    c.rack.modules[i].condition(),
                    c.conversion().capacity_kw,
                    spec.nominal_kw()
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
            ("A guard stops theft and frees stuck plugs.".into(), DIM)
        } else {
            ("No faults detected. Standard cable fitted.".into(), DIM)
        };
    };
    if fault == FaultType::StuckConnector {
        return if queued {
            (
                "A technician will release the latch at the vehicle.".into(),
                GOLD,
            )
        } else {
            (
                format!(
                    "Plug stuck in the vehicle. Hero help is free. Technician ${TECHNICIAN_HOURLY_RATE:.0}/h before coverage."
                ),
                WARNING,
            )
        };
    }
    if !queued && kilowatt_tycoon::systems::garage::eligible(c) {
        return (
            format!(
                "{}. Open Garage to replace the lead with your hero or technician.",
                fault.display_name()
            ),
            WARNING,
        );
    }
    let instruction = if queued {
        "Service requested. A hero at the panel doubles repair speed."
    } else if ui::is_action_recommended(Action::Dispatch, c) {
        return (
            format!(
                "{}. Pay only for parts with a hero. Technician ${TECHNICIAN_HOURLY_RATE:.0}/h before coverage.",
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
    hero: Res<HeroAssignment>,
    profile: Res<PlayerProfile>,
    repairs: super::equipment::Repairs,
    menu: Query<&RadialMenu, With<DockedInspector>>,
    chargers: Query<(&Charger, &BelongsToSite)>,
    drivers: Query<&Driver>,
    sites: Res<MultiSiteManager>,
    clock: Res<GameClock>,
    tech: Res<TechnicianState>,
    mode: Res<super::ViewMode>,
    mut fields: Query<(&Field, &mut Text, &mut TextColor)>,
    mut bars: Query<(&Gauge, &mut Node)>,
) {
    let Ok(menu) = menu.single() else { return };
    let entity = menu.charger_entity;
    let Ok((c, belongs)) = chargers.get(entity) else {
        return;
    };
    let driver = drivers
        .iter()
        .filter(|d| d.assigned_charger == Some(entity))
        .min_by_key(|d| match d.state {
            DriverState::Charging | DriverState::Complete => 0,
            _ if finished(d) => 2,
            _ => 1,
        });
    let queued = tech.is_charger_queued(entity);
    let repair = sites
        .get_site(belongs.site_id)
        .and_then(|site| repairs.progress(entity, c, site));
    for (field, mut text, mut color) in &mut fields {
        let (value, tint) = match field {
            Field::Name => (
                c.id.strip_prefix("chg_")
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
                            c.connector_name(),
                            head
                        ),
                        MINT,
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
            Field::Garage => {
                if queued {
                    ("Garage   ·   Technician assigned".into(), DIM)
                } else if !kilowatt_tycoon::systems::garage::eligible(c) {
                    ("Garage   ·   Resolve current fault first".into(), DIM)
                } else if c.is_charging
                    || c.connectors.engaged.is_some()
                    || driver.is_some_and(|d| d.reserves_bay(false))
                {
                    ("Garage   ·   Clear bay    [J]".into(), GOLD)
                } else if c.current_fault.is_some() {
                    ("Garage   ·   Repair on site    [J]".into(), GOLD)
                } else if c.rack_degraded() {
                    ("Garage   ·   Restore power    [J]".into(), GOLD)
                } else {
                    ("Garage   ·   Customize & service    [J]".into(), MINT)
                }
            }
            Field::Connector => {
                let i = c.inspection_head();
                let wear = c.connectors.heads[i].wear();
                let lead = if c.lead_count() == 2 {
                    [" A", " B"][i]
                } else {
                    ""
                };
                (
                    format!(
                        "Inspect {}{lead}    ·    {}% wear       [I]",
                        c.connector_name(),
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
                            "{:.1} / {:.1} kWh",
                            d.charge_received_kwh, d.charge_needed_kwh
                        )
                    }
                }),
                MINT,
            ),
            Field::Rate => {
                let rate = sites
                    .get_site(belongs.site_id)
                    .map(|site| {
                        let pricing = &site.service_strategy.pricing;
                        let price = pricing.effective_price(
                            clock.game_time,
                            &site.site_energy_config,
                            site.charger_utilization,
                        );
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
            Field::Tech if tech.active_charger() == Some(entity) => (tech.eta_string(), GOLD),
            Field::Tech if queued => ("Service queued".to_string(), GOLD),
            Field::Tech if tech.is_available() => (tech.eta_string(), MINT),
            Field::Tech => ("Busy on another job".to_string(), DIM),
            Field::Guidance if hero.guards(belongs.site_id, entity) => match hero.activity {
                HeroActivity::Preparing => ("Connecting the tester to the panel".into(), GOLD),
                HeroActivity::Assisting => {
                    ("The technician works twice as fast with help.".into(), MINT)
                }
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
                _ if c.current_fault.is_none() => (
                    "Your hero stops theft and hacking here and frees stuck plugs.".into(),
                    MINT,
                ),
                _ => guidance(c, queued, false),
            },
            Field::Guidance => guidance(c, queued, profile.character.is_some()),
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

fn action_text(action: Action, c: &Charger, queued: bool) -> String {
    let dollars = |cost: i32| {
        if cost >= 1000 {
            format!("${},{:03}", cost / 1000, cost % 1000)
        } else {
            format!("${cost}")
        }
    };
    match action {
        Action::Reboot if c.current_fault == Some(FaultType::FirmwareFault) => "Hard reboot".into(),
        Action::Reboot => "Soft reboot".into(),
        Action::Dispatch if queued => "Dispatched".into(),
        Action::Dispatch
            if c.current_fault.is_some() && kilowatt_tycoon::systems::garage::eligible(c) =>
        {
            "Work as tech".into()
        }
        Action::Dispatch => "Dispatch tech".into(),
        Action::UpgradeAntiTheft if c.anti_theft_cable => format!(
            "Sell anti-theft cable     +{}",
            dollars(c.anti_theft_cable_refund())
        ),
        Action::UpgradeAntiTheft => format!(
            "Install anti-theft cable     {}",
            dollars(c.anti_theft_cable_price())
        ),
    }
}

#[allow(clippy::type_complexity)]
fn style_buttons(
    (sites, hero, patrol, profile): (
        Res<MultiSiteManager>,
        Res<HeroAssignment>,
        Res<super::host::Patrol>,
        Res<PlayerProfile>,
    ),
    menu: Query<&RadialMenu, With<DockedInspector>>,
    chargers: Query<&Charger>,
    (tech, game, mode): (Res<TechnicianState>, Res<GameState>, Res<super::ViewMode>),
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
            enabled = ui::is_action_enabled(button.action, c, entity, &tech, Some(&game));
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
            enabled = profile.character.is_some();
            fill = Color::srgb_u8(23, 71, 69);
            stroke = Color::srgb_u8(37, 100, 89);
            tint = MINT;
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
        if flash.is_some() {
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
                    let title = sites
                        .active_site()
                        .zip(profile.character)
                        .map(|(s, k)| patrol.command(entity, c, s, &tech, &hero, k))
                        .unwrap_or_else(|| "No hero selected".to_string());
                    text.set_if_neq(Text::new(title));
                } else if let Some(button) = action {
                    let title = action_text(button.action, c, tech.is_charger_queued(entity));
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
