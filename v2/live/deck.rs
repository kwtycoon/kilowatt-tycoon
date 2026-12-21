//! Floating controls for the 3D site. The drawer hosts the original sidebar,
//! so every tab, transaction and time control uses the simulation's handlers.
use super::ViewMode;
use bevy::{
    prelude::*,
    ui::{FocusPolicy, UiSystems},
};
use kilowatt_tycoon::ui::input::{Button, Interaction};
pub(super) use kilowatt_tycoon::ui::whole_dollars as money;
use kilowatt_tycoon::{
    components::{BelongsToSite, Charger, ChargerState, ConnectorOperation},
    resources::*,
    states::{AppState, SetupStep},
    systems::GameSystemSet,
    ui::{self, SecondaryNav as Tab},
};

pub(super) mod network;
mod speaker;
pub(super) use speaker::speaker;

#[derive(Component, PartialEq, Clone, Copy)]
pub(super) enum Action {
    Open(Tab),
    Sites,
    Manage,
    BackToManage,
    DismissManage,
    Cash,
    Demand,
    Rating,
    Leaders,
    Close,
    Guide,
    Activity,
    Garage,
    Weather,
    Start,
    Traffic,
    Speed(GameSpeed),
}

#[derive(Component, Clone, Copy, Debug)]
enum Label {
    Site,
    Cash,
    Load,
    Rating,
    Bays,
    Weather,
    Time,
    Traffic,
    Start,
    Hint,
}

#[derive(Component)]
pub(super) struct Bar;
#[derive(Component)]
pub(super) struct Hint;
#[derive(Component)]
pub(super) struct Manage;

const MINT: Color = Color::srgb_u8(116, 233, 176);
const WARN: Color = Color::srgb_u8(255, 153, 123);
const GOLD: Color = Color::srgb_u8(255, 202, 79);
const PAPER: Color = Color::srgb_u8(234, 242, 251);

pub(super) fn install(app: &mut App) {
    app.add_systems(Startup, spawn)
        .add_systems(
            Update,
            navigate
                .in_set(GameSystemSet::UiUpdate)
                .before(ui::handle_build_tool_buttons)
                .before(ui::handle_secondary_tab_clicks),
        )
        .add_systems(
            PostUpdate,
            (yield_to_camera, layout, readings, speaker::sync)
                .chain()
                .after(super::observe::track)
                .before(super::sync_camera)
                .before(UiSystems::Prepare),
        );
}

fn panel(node: Node) -> impl Bundle {
    (
        Bar,
        // The spaces between controls are still HUD, never build targets.
        FocusPolicy::Block,
        Interaction::None,
        Node {
            border_radius: BorderRadius::all(px(15)),
            display: Display::None,
            position_type: PositionType::Absolute,
            align_items: AlignItems::Center,
            column_gap: px(6),
            padding: UiRect::all(px(6)),
            border: UiRect::all(px(1)),
            ..node
        },
        BackgroundColor(Color::srgba(0.032, 0.065, 0.103, 0.945)),
        BorderColor::all(Color::srgba(0.72, 0.82, 0.93, 0.24)),
    )
}

// These buttons persist across companies. A sample can start after Startup.
#[derive(Component)]
pub(super) struct SiteControl;

fn label(font: &Handle<Font>, s: &str, size: f32, color: Color) -> impl Bundle + use<> {
    (
        Text::new(s),
        TextFont {
            font: font.clone().into(),
            font_size: FontSize::Px(size),
            ..default()
        },
        TextColor(color),
        Pickable::IGNORE,
    )
}
fn button<T: Component>(action: T) -> impl Bundle {
    (
        Button,
        action,
        Node {
            border_radius: BorderRadius::all(px(9)),
            height: px(40),
            column_gap: px(9),
            align_items: AlignItems::Center,
            justify_content: JustifyContent::Center,
            padding: UiRect::horizontal(px(13)),
            ..default()
        },
    )
}
fn spawn(mut commands: Commands, assets: Res<AssetServer>, mode: Res<ViewMode>) {
    let font = assets.load("kw://v2/art/Lato-Bold.ttf");
    let text = |s: &str, size, color| label(&font, s, size, color);
    let icon = |name: &str, color| {
        (
            ImageNode::new(assets.load(format!("kw://v2/art/icons/{name}.png"))).with_color(color),
            Node {
                width: px(20),
                height: px(20),
                ..default()
            },
            Pickable::IGNORE,
        )
    };
    commands
        .spawn(panel(Node {
            top: px(16),
            left: px(16),
            ..default()
        }))
        .with_children(|row| {
            row.spawn((button(Action::Sites), Name::new("Choose station")))
                .with_children(|b| {
                    b.spawn(icon("pin", GOLD));
                    b.spawn((text("", 18., PAPER), Label::Site));
                    b.spawn(icon("down", PAPER));
                });
            for (key, name, color, action) in [
                (Label::Cash, "coins", MINT, Action::Cash),
                (Label::Load, "zap", GOLD, Action::Demand),
                (Label::Rating, "star", GOLD, Action::Rating),
            ] {
                let mut metric = row.spawn((
                    Button,
                    action,
                    Node {
                        border_radius: BorderRadius::all(px(9)),
                        height: px(40),
                        align_items: AlignItems::Center,
                        column_gap: px(6),
                        padding: UiRect::horizontal(px(9)),
                        ..default()
                    },
                    BackgroundColor(Color::NONE),
                ));
                match action {
                    Action::Cash => {
                        metric.insert((ui::LedgerButton, Name::new("Open ledger")));
                    }
                    Action::Rating => {
                        metric.insert((ui::AchievementBadgeButton, Name::new("Achievements")));
                    }
                    _ => {
                        metric.insert(Name::new("Show energy use"));
                    }
                }
                metric.with_children(|m| {
                    m.spawn(icon(name, color));
                    m.spawn((
                        text("", 17., PAPER),
                        key,
                        Name::new(format!("Reading/Deck/{key:?}")),
                    ));
                });
            }
            row.spawn((button(Action::Activity), Name::new("Station operations")))
                .with_child((
                    text("", 16., PAPER),
                    Label::Bays,
                    Name::new("Reading/Deck/Bays"),
                ));
        });
    commands
        .spawn(panel(Node {
            top: px(16),
            right: px(16),
            ..default()
        }))
        .with_children(|row| {
            speaker(row, &assets);
            super::records::bell(row, &assets);
            row.spawn((
                button(Action::Weather),
                ui::UnitToggleButton,
                ui::TemperatureHoverArea,
                Name::new("Weather and units"),
            ))
            .with_children(|weather| {
                weather.spawn((text("", 15., PAPER), Label::Weather));
                weather.spawn(ui::temperature_tooltip(48.));
            });
            row.spawn((
                text("", 17., PAPER),
                Label::Time,
                Name::new("Reading/Deck/Time"),
                Node {
                    margin: UiRect::horizontal(px(12)),
                    ..default()
                },
            ));
            if mode.connected {
                network::ownership(row, &font);
                return;
            }
            row.spawn((button(Action::Start), ui::StartDayButton))
                .with_child((text("", 16., PAPER), Label::Start));
            for speed in [GameSpeed::RealTime, GameSpeed::Normal, GameSpeed::Fast] {
                let mut control = row.spawn((button(Action::Speed(speed)), ui::SpeedButton(speed)));
                if speed == GameSpeed::RealTime {
                    control.insert(SiteControl);
                }
                control.with_child(text(speed.display_name(), 16., PAPER));
            }
        });
    commands
        .spawn(panel(Node {
            bottom: px(16),
            left: px(16),
            ..default()
        }))
        .with_children(|row| {
            for (tab, name, glyph) in [
                (Tab::BuildChargers, "Build", "hammer"),
                (Tab::Upgrades, "Upgrades", "upgrade"),
            ] {
                row.spawn(button(Action::Open(tab))).with_children(|b| {
                    b.spawn(icon(glyph, GOLD));
                    b.spawn(text(name, 16., PAPER));
                    if tab == Tab::Upgrades {
                        b.spawn((
                            Node {
                                border_radius: BorderRadius::all(px(5)),
                                width: px(21),
                                height: px(21),
                                align_items: AlignItems::Center,
                                justify_content: JustifyContent::Center,
                                border: UiRect::all(px(1)),
                                ..default()
                            },
                            BorderColor::all(GOLD.with_alpha(0.6)),
                            Pickable::IGNORE,
                        ))
                        .with_child(text("U", 13., GOLD));
                    }
                });
            }
            row.spawn((button(Action::Manage), Name::new("Manage station")))
                .with_children(|b| {
                    b.spawn(icon("tune", GOLD));
                    b.spawn(text("Manage", 16., PAPER));
                });
            row.spawn((
                button(Action::Traffic),
                Name::new("Change traffic"),
                SiteControl,
            ))
            .with_child((text("", 16., PAPER), Label::Traffic));
        });
    // Cover only the playing field. The toolbar and live header remain
    // one-click destinations, and a tap beyond the menu only dismisses it.
    commands
        .spawn((
            Name::new("Station management"),
            Manage,
            Action::DismissManage,
            FocusPolicy::Block,
            Interaction::None,
            GlobalZIndex(407),
            Node {
                display: Display::None,
                position_type: PositionType::Absolute,
                width: percent(100),
                top: px(76),
                bottom: px(76),
                align_items: AlignItems::FlexStart,
                padding: UiRect {
                    left: px(16),
                    top: px(8),
                    ..default()
                },
                ..default()
            },
        ))
        .with_children(|backdrop| {
            backdrop
                .spawn((
                    FocusPolicy::Block,
                    Interaction::None,
                    Node {
                        border_radius: BorderRadius::all(px(15)),
                        width: px(380),
                        padding: UiRect::all(px(14)),
                        border: UiRect::all(px(1)),
                        row_gap: px(6),
                        flex_direction: FlexDirection::Column,
                        ..default()
                    },
                    BackgroundColor(Color::srgb_u8(10, 22, 36)),
                    BorderColor::all(Color::srgb_u8(47, 68, 88)),
                    BoxShadow::new(Color::BLACK.with_alpha(0.35), px(0), px(5), px(2), px(14)),
                ))
                .with_children(|menu| {
                    menu.spawn(Node {
                        width: percent(100),
                        height: px(36),
                        align_items: AlignItems::Center,
                        justify_content: JustifyContent::SpaceBetween,
                        ..default()
                    })
                    .with_children(|bar| {
                        bar.spawn(text("Manage station", 23., PAPER));
                        bar.spawn((
                            Button,
                            Action::DismissManage,
                            Name::new("Close Manage"),
                            Node {
                                border_radius: BorderRadius::all(px(9)),
                                width: px(34),
                                height: px(34),
                                align_items: AlignItems::Center,
                                justify_content: JustifyContent::Center,
                                ..default()
                            },
                        ))
                        .with_child(icon("close", PAPER));
                    });
                    for (heading, tint, entries) in [
                        (
                            "SETTINGS",
                            GOLD,
                            [
                                (
                                    Action::Open(Tab::StrategyPricing),
                                    "Pricing",
                                    "Charging rates, idle fees and ads",
                                    "coins",
                                ),
                                (
                                    Action::Open(Tab::StrategyPower),
                                    "Power controls",
                                    "Charging limits, storage and sellback",
                                    "battery",
                                ),
                                (
                                    Action::Open(Tab::StrategyOpex),
                                    "Running costs",
                                    "Maintenance budget and warranty",
                                    "wallet",
                                ),
                            ],
                        ),
                        (
                            "STATION ACTIVITY",
                            MINT,
                            [
                                (
                                    Action::Open(Tab::StatsOperations),
                                    "Operations",
                                    "Check RF, faults, wear and crew status",
                                    "detect",
                                ),
                                (
                                    Action::Garage,
                                    "Garage",
                                    "Service a charger or take the next job",
                                    "wrench",
                                ),
                                (
                                    Action::Open(Tab::StatsSummary),
                                    "Reports",
                                    "Income, visits and grid statistics",
                                    "reports",
                                ),
                            ],
                        ),
                    ] {
                        menu.spawn((
                            text(heading, 13., tint),
                            Node {
                                margin: UiRect::new(px(3), px(0), px(12), px(3)),
                                ..default()
                            },
                        ));
                        for (choice, title, detail, glyph) in entries {
                            let garage = choice == Action::Garage;
                            let (choice, detail) = if garage && mode.connected {
                                (
                                    Action::Open(Tab::Garage),
                                    "Inspect chargers and coordinate repairs",
                                )
                            } else {
                                (choice, detail)
                            };
                            let mut item = menu.spawn((
                                Name::new(title),
                                Node {
                                    border_radius: BorderRadius::all(px(9)),
                                    width: percent(100),
                                    height: px(63),
                                    align_items: AlignItems::Center,
                                    column_gap: px(11),
                                    padding: UiRect::horizontal(px(12)),
                                    ..default()
                                },
                            ));
                            item.insert((Button, choice));
                            if garage && !mode.connected {
                                item.insert(super::garage::Open);
                            }
                            item.with_children(|entry| {
                                entry.spawn(icon(glyph, tint));
                                entry
                                    .spawn((
                                        Node {
                                            flex_direction: FlexDirection::Column,
                                            flex_grow: 1.,
                                            row_gap: px(3),
                                            ..default()
                                        },
                                        Pickable::IGNORE,
                                    ))
                                    .with_children(|column| {
                                        column
                                            .spawn(Node {
                                                align_items: AlignItems::Center,
                                                column_gap: px(9),
                                                ..default()
                                            })
                                            .with_children(|line| {
                                                line.spawn(text(title, 17.5, PAPER));
                                                if garage && !mode.connected {
                                                    line.spawn((
                                                        text("J", 13., tint),
                                                        Node {
                                                            border_radius: BorderRadius::all(px(4)),
                                                            padding: UiRect::horizontal(px(5)),
                                                            border: UiRect::all(px(1)),
                                                            ..default()
                                                        },
                                                        BorderColor::all(tint.with_alpha(0.5)),
                                                    ));
                                                }
                                            });
                                        column.spawn(text(
                                            detail,
                                            14.,
                                            Color::srgb_u8(179, 199, 218),
                                        ));
                                    });
                                entry.spawn(icon("next", PAPER));
                            });
                        }
                    }
                });
        });
    commands
        .spawn((
            panel(Node {
                bottom: px(80),
                left: px(16),
                max_width: px(520),
                ..default()
            }),
            Hint,
        ))
        .with_children(|hint| {
            hint.spawn(button(Action::Guide)).with_children(|b| {
                b.spawn(icon("hammer", GOLD));
                b.spawn((text("", 16., GOLD), Label::Hint));
                b.spawn(text("›", 22., GOLD));
            });
        });
}

fn active(tab: Tab, nav: &ui::NavigationState) -> bool {
    match tab {
        Tab::BuildChargers => nav.primary == ui::PrimaryNav::Build,
        Tab::StatsSummary => matches!(nav.secondary, Tab::StatsSummary | Tab::StatsPower),
        _ => nav.secondary == tab,
    }
}

/// Leaving a tool also ends its placement gesture. A held mouse button must
/// never continue a sale or purchase on another page.
pub(super) fn cancel_tool(build: &mut BuildState) {
    build.cancel_placement();
}

#[allow(clippy::type_complexity)]
fn navigate(
    (mut feedback, mut station_input): (Option<ResMut<ui::ControlFeedback>>, ui::StationInput),
    mut review: MessageReader<ui::ReviewPanel>,
    (mut mode, mut nav, mut energy): (
        ResMut<ViewMode>,
        ResMut<ui::NavigationState>,
        ResMut<super::management::EnergyView>,
    ),
    mut sites: ResMut<MultiSiteManager>,
    mut build: ResMut<BuildState>,
    mut selected: ResMut<SelectedChargerEntity>,
    actions: Query<
        (
            &Interaction,
            Option<&Action>,
            Has<super::management::PowerControls>,
            Option<&ui::SecondaryTabButton>,
        ),
        Changed<Interaction>,
    >,
) {
    let requested = ui::ReviewPanel::requested_tab(&mut review, sites.viewed_site_id);
    if !mode.compact || mode.photo.is_some() || mode.local_menu {
        return;
    }
    let pressed = actions.iter().filter_map(|(state, action, power, tab)| {
        (*state == Interaction::Pressed && (power || action.is_some() || tab.is_some()))
            .then_some((action.copied(), power.then_some(Tab::StrategyPower)))
    });
    for (action, panel) in pressed.chain(requested.map(|tab| (None, Some(tab)))) {
        mode.view_controls = false;
        if action != Some(Action::Manage) {
            mode.manage = false;
        }

        // There is nothing to inspect on a new lot. The empty status
        // opens the charger catalog just like the first-build prompt.
        let action = match panel.map(Action::Open).or(action) {
            Some(Action::Activity)
                if sites
                    .active_site()
                    .is_some_and(|s| s.grid.get_charger_bays().is_empty()) =>
            {
                Some(Action::Open(Tab::BuildChargers))
            }
            Some(Action::Activity) => Some(Action::Open(Tab::StatsOperations)),
            other => other,
        };
        if matches!(
            action,
            Some(
                Action::Manage
                    | Action::BackToManage
                    | Action::Open(_)
                    | Action::Sites
                    | Action::Guide
            )
        ) {
            energy.open = false;
            mode.follow.enabled = false;
            mode.confirm_rental = None;
            // Keep the inspected bay as Garage's target while choosing.
            if !matches!(action, Some(Action::Manage | Action::BackToManage)) {
                selected.0 = None;
            }
        }
        match action {
            Some(Action::Manage | Action::BackToManage) => {
                cancel_tool(&mut build);
                mode.manage = !mode.manage;
                mode.locations = false;
                mode.confirm_rental = None;
                mode.drawer = false;
            }
            Some(Action::Open(tab)) => {
                mode.locations = false;
                mode.drawer = panel.is_some() || !(mode.drawer && active(tab, &nav));
                cancel_tool(&mut build);
                if mode.drawer {
                    nav.set_secondary(tab);
                }
            }
            Some(Action::Close) => {
                cancel_tool(&mut build);
                mode.drawer = false;
            }
            Some(Action::Sites) => {
                cancel_tool(&mut build);
                mode.locations = !mode.locations;
                mode.confirm_rental = None;
                mode.drawer = false;
            }
            Some(Action::Traffic) => {
                if let Some(site) = sites.active_site_mut() {
                    if station_input.shared() {
                        let _ =
                            station_input.act(site.id, kilowatt_tycoon::network::Action::Traffic);
                    } else {
                        site.demand_state.traffic = site.demand_state.traffic.next();
                        if let Some(feedback) = &mut feedback {
                            feedback.report(site.id, "Traffic", Ok(()));
                        }
                    }
                }
            }
            Some(Action::Guide | Action::Start) => {
                cancel_tool(&mut build);
                mode.locations = false;
                // The shared StartDayButton handler still owns opening and
                // pausing. A failed check should take you to the missing item.
                if !build.is_open
                    && let Some((tab, _)) = sites.active_site().and_then(guide)
                {
                    energy.open = false;
                    mode.follow.enabled = false;
                    selected.0 = None;
                    nav.set_secondary(tab);
                    mode.drawer = true;
                } else {
                    mode.drawer = false;
                }
            }
            _ => {}
        }
    }
}

// The camera toolbar can be opened from any page, including the lot picker.
// Never leave a purchase or sale armed behind it.
fn yield_to_camera(
    mut mode: ResMut<ViewMode>,
    mut build: ResMut<BuildState>,
    keys: Res<ButtonInput<KeyCode>>,
) {
    if !mode.compact || mode.flat || mode.photo.is_some() {
        return;
    }
    let visit = mode.focus.is_some() && keys.any_just_pressed([KeyCode::KeyV, KeyCode::KeyC]);
    if (mode.view_controls || mode.follow.enabled || visit)
        && (mode.drawer || mode.locations || mode.manage)
    {
        cancel_tool(&mut build);
        mode.drawer = false;
        mode.locations = false;
        mode.confirm_rental = None;
        mode.manage = false;
    }
}

#[allow(clippy::too_many_arguments)]
pub(super) fn layout(
    mut mode: ResMut<ViewMode>,
    nav: Res<ui::NavigationState>,
    sites: Res<MultiSiteManager>,
    state: Res<State<AppState>>,
    setup: Option<Res<SetupStep>>,
    tutorial: Res<TutorialState>,
    roots: Query<(Entity, &Children), With<ui::HudRoot>>,
    bars: Query<Entity, (With<Bar>, Without<Hint>)>,
    mut nodes: Query<(
        &mut Node,
        Has<ui::MiddleAreaRoot>,
        Has<ui::TicketListContainer>,
    )>,
    manage: Single<Entity, With<Manage>>,
    mut build: ResMut<BuildState>,
) {
    let was = mode.compact;
    let in_game = *state.get() == AppState::Playing
        && setup.is_none()
        && !tutorial.current_step.is_some_and(|s| s.shows_modal())
        && sites.active_site().is_some();
    mode.compact = !mode.flat && in_game;
    if !mode.compact {
        mode.locations = false;
    } else if !was && !mode.drawer {
        // The original sidebar starts with L2 selected. With the sidebar
        // hidden, a first tap must be safe to use for inspection.
        cancel_tool(&mut build);
    }
    let show = |yes| if yes { Display::Flex } else { Display::None };
    if !mode.compact || mode.photo.is_some() || mode.drawer || mode.locations {
        mode.manage = false;
    }
    nodes.get_mut(*manage).unwrap().0.display = show(mode.manage);
    for (root, children) in &roots {
        if let Ok((mut node, ..)) = nodes.get_mut(root) {
            node.display = show(in_game);
        }
        if !in_game || (!mode.compact && !was) {
            continue;
        }
        for child in children.iter() {
            let Ok((mut node, middle, tickets)) = nodes.get_mut(child) else {
                continue;
            };
            if tickets {
                continue;
            }
            let sidebar = mode.drawer && nav.secondary != Tab::Upgrades;
            node.display = show(!mode.compact || (middle && sidebar));
            if middle {
                node.width = if mode.compact { px(380) } else { percent(100) };
                node.margin = if mode.compact {
                    UiRect {
                        left: px(16),
                        top: px(84),
                        bottom: px(84),
                        ..default()
                    }
                } else {
                    UiRect::ZERO
                };
            }
        }
    }
    for entity in &bars {
        nodes.get_mut(entity).unwrap().0.display = show(mode.compact);
    }
}

// Base the shortcut on the same validation that starts the day. The
// secondary drawer explains placement and pricing for each type of lot.
fn guide(site: &SiteState) -> Option<(Tab, String)> {
    let grid = &site.grid;
    let check = grid.validate_for_open();
    if check.can_open {
        return None;
    }
    let pads = grid.get_charger_bays();
    if grid.transformer_outage() {
        Some((
            Tab::BuildInfra,
            "Replace failed transformers to restore power".into(),
        ))
    } else if pads.is_empty() {
        let prompt = match site.archetype {
            SiteArchetype::ScooterHub => "Build a Level 2 charger for two-wheelers",
            SiteArchetype::FleetDepot => "Build a DC charger for heavy vehicles",
            _ => "Build your first charger",
        };
        Some((Tab::BuildChargers, prompt.into()))
    } else if !grid.has_transformer() && pads.iter().any(|(_, _, pad)| pad.is_dcfc()) {
        Some((Tab::BuildInfra, "Add a transformer for DC charging".into()))
    } else {
        Some((Tab::BuildInfra, check.issues.into_iter().next()?))
    }
}

/// A released latch clears the fault before the customer has stowed the
/// plug. Keep that bay in use until the physical handoff has ended.
#[derive(Clone, Copy, Default, PartialEq, Eq)]
pub(super) struct Bays {
    charging: usize,
    handling: usize,
    ready: usize,
    offline: usize,
    held: usize,
    faults: usize,
    worn: usize,
    disabled: usize,
}
impl Bays {
    pub(super) fn at(
        id: SiteId,
        chargers: &Query<(Entity, &Charger, &BelongsToSite)>,
        leads: &Query<&ConnectorOperation>,
    ) -> Self {
        let mut b = Self::default();
        for (entity, charger, owner) in chargers {
            if owner.site_id != id {
                continue;
            }
            if charger.current_fault.is_none() {
                b.worn += charger.worn_leads().count();
            }
            match charger.state() {
                ChargerState::Available if leads.iter().any(|op| op.charger == entity) => {
                    b.handling += 1
                }
                ChargerState::Available if charger.reserved_for_service() => b.held += 1,
                // Active sessions can finish without a connection. Only an
                // idle bay loses its ability to accept a new driver.
                ChargerState::Available if charger.link == kwt_engine::rf::LinkState::Offline => {
                    b.offline += 1
                }
                ChargerState::Available => b.ready += 1,
                ChargerState::Charging
                    if charger.requested_power_kw == 0. && charger.connectors.engaged.is_some() =>
                {
                    b.handling += 1
                }
                ChargerState::Charging => b.charging += 1,
                ChargerState::Warning | ChargerState::Offline => b.faults += 1,
                ChargerState::Disabled => b.disabled += 1,
            }
        }
        b
    }

    pub(super) fn status(self) -> (String, Color) {
        if self == Self::default() {
            return ("No chargers".into(), GOLD);
        }
        let mut info = if self.handling > 0 {
            format!(
                "{} in use  ·  {} ready",
                self.charging + self.handling,
                self.ready
            )
        } else {
            format!("{} charging  ·  {} ready", self.charging, self.ready)
        };
        let primary_len = info.len();
        if self.held > 0 {
            info.push_str(&format!("  ·  {} held", self.held));
        }
        if self.offline > 0 {
            info.push_str(&format!("  ·  {} offline", self.offline));
        }
        if self.disabled > 0 {
            info.push_str(&format!("  ·  {} disabled", self.disabled));
        }
        if self.faults > 0 {
            let suffix = if self.faults == 1 { "" } else { "s" };
            info.push_str(&format!("  ·  {} fault{suffix}", self.faults));
        } else if self.worn > 0 {
            info.push_str(&format!("  ·  {} worn", self.worn));
        }
        // A single warning fits beside the counts. Wrap longer lists before
        // the first warning so the clock and bell stay clear.
        if info.chars().count() > 40 {
            info.replace_range(primary_len..primary_len + "  ·  ".len(), "\n");
        }
        let color = if self.faults > 0 {
            WARN
        } else if self.disabled + self.held + self.worn + self.offline > 0 {
            GOLD
        } else {
            MINT
        };
        (info, color)
    }
}

#[allow(clippy::too_many_arguments)]
fn readings(
    session: Option<Res<kilowatt_tycoon::network::Session>>,
    mode: Res<ViewMode>,
    clock: Res<GameClock>,
    tutorial: Res<TutorialState>,
    environment: Res<EnvironmentState>,
    units: Res<UnitSystem>,
    sites: Res<MultiSiteManager>,
    game: Res<GameState>,
    build: Res<BuildState>,
    nav: Res<ui::NavigationState>,
    chargers: Query<(Entity, &Charger, &BelongsToSite)>,
    leads: Query<&ConnectorOperation>,
    mut hint: Single<&mut Node, With<Hint>>,
    mut fields: Query<(&mut Text, &mut TextColor, &Label)>,
    mut buttons: Query<(&Action, &Interaction, &mut BackgroundColor)>,
) {
    let restricted = ui::station_restriction(session.as_deref()).is_some();
    let opening = sites
        .active_site()
        .filter(|_| mode.compact && !build.is_open)
        .and_then(guide);
    hint.display = if opening.is_some()
        && !mode.drawer
        && !mode.locations
        && !mode.manage
        && !tutorial.is_active()
    {
        Display::Flex
    } else {
        Display::None
    };
    if !mode.compact {
        return;
    }
    let Some(site) = sites.active_site() else {
        return;
    };
    let (summary, tint) = Bays::at(site.id, &chargers, &leads).status();
    for (mut text, mut color, label) in &mut fields {
        let value = match label {
            Label::Site => super::locations::station_label(&sites, site),
            Label::Traffic => {
                color.set_if_neq(TextColor(if restricted {
                    Color::srgb_u8(169, 183, 202)
                } else {
                    PAPER
                }));
                format!("Traffic · {:?}", site.demand_state.traffic)
            }
            Label::Cash => money(game.cash),
            Label::Load => format!("{:.0} kVA", site.phase_loads.total_load()),
            Label::Rating => format!("{}/100", game.reputation),
            Label::Bays => {
                color.set_if_neq(TextColor(tint));
                summary.clone()
            }
            Label::Weather => {
                let temperature = environment.temperature_for_site(site.archetype);
                let name = match environment.weather.current_weather {
                    WeatherType::Rainy if temperature <= 32. => "Snow",
                    WeatherType::Rainy => "Rain",
                    WeatherType::Cold if temperature <= 32. => "Flurries",
                    WeatherType::Cold => "Cold",
                    WeatherType::Heatwave => "Heatwave",
                    WeatherType::Sunny => "Sunny",
                    WeatherType::Overcast => "Cloudy",
                };
                let local = units.format_temp(temperature).replace(' ', "°");
                let limit = environment
                    .weather
                    .current_weather
                    .charging_multiplier(temperature);
                if limit < 0.995 {
                    color.set_if_neq(TextColor(GOLD));
                    format!("{name}  {local}\n{:.0}% power", 100. * limit)
                } else {
                    color.set_if_neq(TextColor(PAPER));
                    format!("{name}  {local}")
                }
            }
            Label::Time if clock.day_ending => format!("Day {}     Closing", clock.day),
            Label::Time => format!("Day {}     {}", clock.day, clock.time_of_day_12h()),
            Label::Start => {
                color.set_if_neq(TextColor(if !build.is_open || clock.is_paused() {
                    Color::srgb_u8(9, 26, 35)
                } else {
                    PAPER
                }));
                if !build.is_open {
                    "Start day"
                } else if clock.is_paused() {
                    "Resume"
                } else {
                    "Pause"
                }
                .to_string()
            }
            Label::Hint => match &opening {
                Some((_, hint)) => hint.clone(),
                None => continue,
            },
        };
        if text.0 != value {
            text.0 = value;
        }
    }
    for (action, interaction, mut bg) in &mut buttons {
        let on = match action {
            Action::Open(tab) => mode.drawer && active(*tab, &nav),
            Action::Speed(speed) => clock.speed == *speed,
            Action::Start => !build.is_open || clock.is_paused(),
            Action::Sites => mode.locations,
            Action::Manage => {
                mode.manage
                    || (mode.drawer
                        && matches!(
                            nav.primary,
                            ui::PrimaryNav::Strategy | ui::PrimaryNav::Stats
                        ))
            }
            Action::DismissManage | Action::BackToManage => false,
            Action::Close | Action::Cash | Action::Demand | Action::Rating | Action::Leaders => {
                false
            }
            Action::Guide | Action::Weather => false,
            Action::Activity => mode.drawer && nav.secondary == Tab::StatsOperations,
            Action::Garage | Action::Traffic => false,
        };
        let color = if *action == Action::Traffic && restricted {
            Color::NONE
        } else if *action == Action::Start && on {
            match (opening.is_some(), *interaction == Interaction::None) {
                (true, true) => GOLD,
                (false, true) => MINT,
                (true, false) => Color::srgb_u8(255, 222, 141),
                _ => Color::srgb_u8(166, 250, 210),
            }
        } else if *interaction != Interaction::None {
            Color::srgb_u8(58, 79, 102)
        } else if matches!(action, Action::Cash | Action::Rating | Action::Demand) {
            Color::NONE
        } else if *action == Action::Guide {
            Color::srgb_u8(87, 65, 27)
        } else if on {
            Color::srgb_u8(23, 98, 87)
        } else if matches!(
            action,
            Action::Garage
                | Action::Open(
                    Tab::StatsSummary
                        | Tab::StatsOperations
                        | Tab::Garage
                        | Tab::StrategyPricing
                        | Tab::StrategyPower
                        | Tab::StrategyOpex
                )
        ) {
            Color::srgb_u8(23, 38, 56)
        } else {
            Color::WHITE.with_alpha(0.055)
        };
        bg.set_if_neq(BackgroundColor(color));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn notices_open_the_current_site_once_without_a_game_command() {
        let mut app = App::new();
        app.insert_resource(ViewMode {
            compact: true,
            connected: true,
            ..default()
        })
        .init_resource::<kilowatt_tycoon::network::Session>()
        .init_resource::<ui::NavigationState>()
        .init_resource::<super::super::management::EnergyView>()
        .init_resource::<SelectedChargerEntity>()
        .init_resource::<MultiSiteManager>()
        .insert_resource(BuildState {
            selected_tool: BuildTool::Sell,
            is_dragging: true,
            ..default()
        })
        .add_message::<ui::ReviewPanel>()
        .add_systems(Update, navigate);
        let here = SiteId(1);
        let other = SiteId(2);
        app.world_mut()
            .resource_mut::<MultiSiteManager>()
            .viewed_site_id = Some(here);
        app.world_mut().write_message(ui::ReviewPanel {
            site: other,
            tab: Tab::StrategyPower,
        });
        app.update();
        assert!(!app.world().resource::<ViewMode>().drawer);
        assert!(app.world().resource::<BuildState>().is_dragging);

        for tab in [
            Tab::StrategyPower,
            Tab::StrategyPower,
            Tab::BuildSecurity,
            Tab::BuildSecurity,
        ] {
            for site in [here, here, other] {
                app.world_mut().write_message(ui::ReviewPanel { site, tab });
            }
            app.update();
            assert!(app.world().resource::<ViewMode>().drawer);
            assert_eq!(app.world().resource::<ui::NavigationState>().secondary, tab);
            assert_eq!(
                app.world().resource::<BuildState>().selected_tool,
                BuildTool::Select
            );
            assert!(!app.world().resource::<BuildState>().is_dragging);
        }
        app.world_mut().resource_mut::<ViewMode>().drawer = false;
        app.world_mut()
            .resource_mut::<MultiSiteManager>()
            .viewed_site_id = Some(other);
        app.update();
        assert!(!app.world().resource::<ViewMode>().drawer);
        assert!(
            app.world_mut()
                .resource_mut::<kilowatt_tycoon::network::Session>()
                .take_batch()
                .is_none()
        );
    }

    #[test]
    fn leaving_a_build_tab_cancels_placement_and_drag_but_retapping_keeps_the_tool() {
        let mut app = App::new();
        app.insert_resource(ViewMode {
            compact: true,
            drawer: true,
            ..default()
        })
        .init_resource::<ui::NavigationState>()
        .init_resource::<super::super::management::EnergyView>()
        .init_resource::<SelectedChargerEntity>()
        .init_resource::<MultiSiteManager>()
        .add_message::<ui::ReviewPanel>()
        .add_systems(Update, (navigate, ui::handle_secondary_tab_clicks).chain());
        let tab = |app: &mut App, tab| {
            let button = app
                .world_mut()
                .spawn((ui::SecondaryTabButton { tab }, Interaction::Pressed))
                .id();
            app.update();
            app.world_mut().despawn(button);
        };
        for (tool, page, next) in [
            (BuildTool::Sell, Tab::BuildChargers, Tab::BuildInfra),
            (BuildTool::RfBooster, Tab::BuildSecurity, Tab::BuildInfra),
            (
                BuildTool::SecuritySystem,
                Tab::BuildSecurity,
                Tab::BuildAmenities,
            ),
            (
                BuildTool::BatteryStorage,
                Tab::BuildInfra,
                Tab::BuildAmenities,
            ),
            (
                BuildTool::AmenityWifiRestrooms,
                Tab::BuildAmenities,
                Tab::BuildSecurity,
            ),
        ] {
            app.insert_resource(BuildState {
                selected_tool: tool,
                is_open: true,
                is_dragging: true,
                last_placed_tile: Some((2, 3)),
            });
            app.world_mut()
                .resource_mut::<ui::NavigationState>()
                .set_secondary(page);
            tab(&mut app, page);
            assert_eq!(app.world().resource::<BuildState>().selected_tool, tool);
            tab(&mut app, next);
            let build = app.world().resource::<BuildState>();
            assert_eq!(build.selected_tool, BuildTool::Select);
            assert!(build.is_open && !build.is_dragging && build.last_placed_tile.is_none());
            assert_eq!(
                app.world().resource::<ui::NavigationState>().secondary,
                next
            );
            assert!(app.world().resource::<ViewMode>().drawer);
        }
    }

    #[test]
    fn blocked_start_opens_the_missing_build_step_until_the_site_can_open() {
        let mut app = App::new();
        app.insert_resource(ViewMode {
            compact: true,
            ..default()
        })
        .init_resource::<ui::NavigationState>()
        .init_resource::<super::super::management::EnergyView>()
        .init_resource::<SelectedChargerEntity>()
        .init_resource::<MultiSiteManager>()
        .init_resource::<BuildState>()
        .init_resource::<GameClock>()
        .init_resource::<GameState>()
        .init_resource::<NextState<AppState>>()
        .add_message::<ui::ReviewPanel>()
        .add_systems(Update, (navigate, ui::handle_start_day_button).chain());
        let id = SiteId(12);
        let mut site = SiteState::new(
            id,
            SiteArchetype::ParkingLot,
            "Starter".into(),
            500.,
            50.,
            1,
            (16, 12),
        );
        site.grid
            .set_tile_content(5, 5, TileContent::ParkingBaySouth);
        site.grid.set_tile_content(5, 6, TileContent::Lot);
        let mut sites = app.world_mut().resource_mut::<MultiSiteManager>();
        sites.viewed_site_id = Some(id);
        sites.owned_sites.insert(id, site);
        let press = |app: &mut App| {
            let e = app
                .world_mut()
                .spawn((Action::Start, ui::StartDayButton, Interaction::Pressed))
                .id();
            app.update();
            app.world_mut().despawn(e);
        };
        app.world_mut()
            .resource_mut::<super::super::management::EnergyView>()
            .open = true;
        press(&mut app);
        assert!(
            !app.world()
                .resource::<super::super::management::EnergyView>()
                .open
        );
        assert!(!app.world().resource::<BuildState>().is_open);
        assert!(app.world().resource::<ViewMode>().drawer);
        assert_eq!(
            app.world().resource::<ui::NavigationState>().secondary,
            Tab::BuildChargers
        );
        app.world_mut()
            .resource_mut::<MultiSiteManager>()
            .active_site_mut()
            .unwrap()
            .grid
            .place_charger(5, 5, ChargerPadType::DCFC150)
            .unwrap();
        press(&mut app);
        assert!(!app.world().resource::<BuildState>().is_open);
        assert_eq!(
            app.world().resource::<ui::NavigationState>().secondary,
            Tab::BuildInfra
        );
        app.world_mut()
            .resource_mut::<MultiSiteManager>()
            .active_site_mut()
            .unwrap()
            .grid
            .place_transformer(1, 1, 500.)
            .unwrap();
        press(&mut app);
        assert!(app.world().resource::<BuildState>().is_open);
        assert_eq!(
            app.world()
                .resource::<GameState>()
                .daily_history
                .current_day
                .site_id,
            Some(id)
        );
        assert!(!app.world().resource::<ViewMode>().drawer);
    }

    #[test]
    fn station_counts_keep_one_warning_inline_and_wrap_longer_lists() {
        let bays = Bays {
            ready: 6,
            faults: 2,
            ..default()
        };
        assert_eq!(bays.status().0, "0 charging  ·  6 ready  ·  2 faults");
        let busy = Bays {
            disabled: 1,
            ..bays
        };
        assert_eq!(
            busy.status().0,
            "0 charging  ·  6 ready\n1 disabled  ·  2 faults"
        );
    }

    #[test]
    fn offline_chargers_finish_active_sessions_but_never_count_as_ready_or_faulted() {
        let mut app = App::new();
        for charging in [true, false, false] {
            app.world_mut().spawn((
                Charger {
                    is_charging: charging,
                    link: kwt_engine::rf::LinkState::Offline,
                    ..default()
                },
                BelongsToSite::new(SiteId(1)),
            ));
        }
        app.add_systems(
            Update,
            |chargers: Query<(Entity, &Charger, &BelongsToSite)>,
             leads: Query<&ConnectorOperation>| {
                let counts = Bays::at(SiteId(1), &chargers, &leads);
                assert_eq!(
                    counts.status(),
                    ("1 charging  ·  0 ready  ·  2 offline".into(), GOLD)
                );
            },
        );
        app.update();
    }

    #[test]
    fn activity_uses_only_this_station_and_excludes_disabled_units_from_ready() {
        let mut app = App::new();
        for (site, charging, disabled) in [
            (1, true, false),
            (1, false, true),
            (1, false, false),
            (2, true, false),
        ] {
            app.world_mut().spawn((
                Charger {
                    is_charging: charging,
                    is_disabled: disabled,
                    ..default()
                },
                BelongsToSite::new(SiteId(site)),
            ));
        }
        let charger = app
            .world_mut()
            .spawn((Charger::default(), BelongsToSite::new(SiteId(1))))
            .id();
        let driver = app
            .world_mut()
            .spawn(ConnectorOperation {
                charger,
                phase: kilowatt_tycoon::components::PlugPhase::Returning,
            })
            .id();
        app.add_systems(
            Update,
            |chargers: Query<(Entity, &Charger, &BelongsToSite)>,
             leads: Query<&ConnectorOperation>| {
                let counts = Bays::at(SiteId(1), &chargers, &leads);
                let handling = usize::from(!leads.is_empty());
                assert_eq!(
                    (
                        counts.charging,
                        counts.handling,
                        counts.ready,
                        counts.disabled
                    ),
                    (1, handling, 2 - handling, 1)
                );
                assert!(counts.status().0.starts_with(if handling == 1 {
                    "2 in use  ·  1 ready"
                } else {
                    "1 charging  ·  2 ready"
                }));
            },
        );
        app.update();
        app.world_mut().despawn(driver);
        app.update();
    }
}
