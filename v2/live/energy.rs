//! The meter dashboard is a view into the same dispatch as the 3D lines.
//! Time-series readings belong to the station and survive a view change.
use super::management::{EnergyButton, EnergyView, PowerControls};
use bevy::{
    prelude::*,
    ui::{FocusPolicy, UiSystems},
};
use kilowatt_tycoon::ui::input::{Button, Interaction};
use kilowatt_tycoon::{
    resources::{BuildState, CharacterKind, GameClock, MultiSiteManager, PlayerProfile},
    states::AppState,
    ui::meter_amount as amount,
};

mod layout;
mod model;
use model::{COLUMNS, Readings};

const INK: Color = Color::srgb_u8(13, 22, 34);
const PANEL: Color = Color::srgb_u8(19, 31, 47);
const TILE: Color = Color::srgb_u8(28, 44, 63);
const LINE: Color = Color::srgb_u8(51, 70, 93);
const PAPER: Color = Color::srgb_u8(239, 246, 254);
const DIM: Color = Color::srgb_u8(171, 190, 211);
const GRID: Color = Color::srgb_u8(110, 188, 255);
const GOLD: Color = Color::srgb_u8(255, 196, 66);
const STORAGE: Color = Color::srgb_u8(179, 156, 255);
const MINT: Color = Color::srgb_u8(108, 227, 178);
const EXPORT: Color = Color::srgb_u8(92, 215, 220);
const WARNING: Color = Color::srgb_u8(255, 131, 115);

#[derive(Component)]
pub(super) struct EnergyPanel {
    density: f32,
}

#[derive(Component)]
struct Close;

#[derive(Component, Copy, Clone, Debug)]
enum Field {
    Status,
    SupplyLabel,
    Load,
    Total,
    Charger(usize),
    Percent,
    Supply(usize),
    Use(usize),
    SolarRating,
    Battery,
    Charge,
    Average,
    Peak,
    Axis(usize),
    Time(usize),
    Empty,
    Tariff,
    ImportRate,
    ExportRate,
    DemandRate,
    EnergyCost,
    ExportCredit,
    DemandCost,
    Net,
}

#[derive(Component, Copy, Clone)]
enum Mark {
    Load,
    Charge,
    Supply(usize),
    Use(usize),
    Column(usize),
    TestCell,
}

pub(super) fn install(app: &mut App) {
    app.add_systems(Startup, mount).add_systems(
        PostUpdate,
        (layout::fit, refresh).chain().before(UiSystems::Prepare),
    );
}

fn rect(x: f32, y: f32, width: f32, height: f32) -> Node {
    Node {
        position_type: PositionType::Absolute,
        top: px(y),
        left: px(x),
        width: px(width),
        height: px(height),
        ..default()
    }
}

const LOAD_Y: f32 = 87.;
const BALANCE_Y: f32 = 124.;
const CHARGE_Y: f32 = 298.;
const BASELINE: f32 = 413.;

fn split_cell(show: bool) -> Node {
    Node {
        display: if show { Display::Flex } else { Display::None },
        flex_grow: 1.,
        flex_basis: px(0.),
        min_width: px(0.),
        flex_direction: FlexDirection::Column,
        align_items: AlignItems::Center,
        justify_content: JustifyContent::Center,
        ..default()
    }
}

fn mount(mut commands: Commands, server: Res<AssetServer>) {
    let font = server.load("kw://v2/art/Lato-Bold.ttf");
    let face = |size| TextFont {
        font: font.clone().into(),
        font_size: FontSize::Px(size),
        ..default()
    };
    // The core's UiScale uses a minimum 1600 x 900 design space.
    commands
        .spawn((
            EnergyPanel { density: 1. },
            Name::new("Energy dashboard"),
            GlobalZIndex(400),
            Node {
                border_radius: BorderRadius::all(px(13.)),
                position_type: PositionType::Absolute,
                top: px(layout::TOP),
                right: px(layout::RIGHT),
                width: px(layout::WIDTH),
                height: px(layout::HEIGHT),
                display: Display::None,
                border: UiRect::all(px(1.)),
                ..default()
            },
            BackgroundColor(PANEL),
            BorderColor::all(LINE),
            BoxShadow::new(
                Color::BLACK.with_alpha(0.34),
                px(0.),
                px(6.),
                px(1.),
                px(20.),
            ),
            FocusPolicy::Block,
            Interaction::None,
        ))
        .with_children(|p| {
            let block = |p: &mut ChildSpawnerCommands, n: Node, color, radius| {
                p.spawn((
                    Node {
                        border_radius: BorderRadius::all(px(radius)),
                        ..n
                    },
                    BackgroundColor(color),
                    Pickable::IGNORE,
                ));
            };
            // Labels are left aligned. Readouts use a right inset so digits
            // never move the position of their units.
            let label = |p: &mut ChildSpawnerCommands, x: f32, y: f32, text: &str, size, color| {
                p.spawn((
                    Text::new(text),
                    face(size),
                    TextColor(color),
                    TextLayout::default().with_no_wrap(),
                    Node {
                        position_type: PositionType::Absolute,
                        left: px(x),
                        top: px(y),
                        ..default()
                    },
                    Pickable::IGNORE,
                ));
            };
            let value =
                |p: &mut ChildSpawnerCommands, field: Field, x: f32, y: f32, size, color| {
                    p.spawn((
                        field,
                        Name::new(format!("Reading/Energy/{field:?}")),
                        Text::new(""),
                        face(size),
                        TextColor(color),
                        TextLayout::default().with_no_wrap(),
                        Node {
                            position_type: PositionType::Absolute,
                            right: px(364. - x),
                            top: px(y),
                            ..default()
                        },
                        Pickable::IGNORE,
                    ));
                };

            p.spawn((
                ImageNode::new(server.load("kw://v2/art/icons/zap.png")).with_color(GOLD),
                rect(17., 15., 23., 23.),
                Pickable::IGNORE,
            ));
            label(p, 49., 12., "Energy", 21., PAPER);
            p.spawn((
                Button,
                PowerControls,
                Name::new("Energy controls"),
                Node {
                    border_radius: BorderRadius::all(px(7.)),
                    justify_content: JustifyContent::Center,
                    align_items: AlignItems::Center,
                    ..rect(138., 10., 86., 32.)
                },
                BackgroundColor(TILE),
            ))
            .with_child((
                Text::new("Controls"),
                face(14.),
                TextColor(PAPER),
                Pickable::IGNORE,
            ));
            value(p, Field::Status, 294., 18., 13., MINT);
            p.spawn((
                Button,
                EnergyButton,
                Name::new("Close Energy"),
                Close,
                Node {
                    border_radius: BorderRadius::all(px(7.)),
                    justify_content: JustifyContent::Center,
                    align_items: AlignItems::Center,
                    ..rect(311., 10., 36., 32.)
                },
                BackgroundColor(TILE),
            ))
            .with_child((
                Text::new("×"),
                face(22.),
                TextColor(PAPER),
                Pickable::IGNORE,
            ));

            block(p, rect(0., 52., 364., 1.), LINE, 0.);
            p.spawn((
                Field::SupplyLabel,
                Name::new("Reading/Energy/SupplyLabel"),
                Text::new("Grid load"),
                face(13.),
                TextColor(PAPER),
                TextLayout::default().with_no_wrap(),
                Node {
                    position_type: PositionType::Absolute,
                    left: px(18.),
                    top: px(60.),
                    ..default()
                },
                Pickable::IGNORE,
            ));
            value(p, Field::Load, 278., 61., 14., DIM);
            value(p, Field::Percent, 346., 57., 20., GRID);
            for (y, mark) in [(LOAD_Y, Mark::Load), (CHARGE_Y, Mark::Charge)] {
                block(p, rect(18., y, 328., 6.), LINE, 3.);
                p.spawn((
                    mark,
                    Node {
                        border_radius: BorderRadius::all(px(3.)),
                        ..rect(18., y, 0., 6.)
                    },
                    BackgroundColor(STORAGE),
                    Pickable::IGNORE,
                ));
            }

            // Both power bars share a scale. The two lists are the complete
            // incoming and outgoing sides of the same instantaneous balance.
            for (x, title, rows) in [
                (
                    18.,
                    "SUPPLY",
                    &[
                        ("Grid import", GRID),
                        ("Solar", GOLD),
                        ("Battery out", STORAGE),
                    ][..],
                ),
                (
                    192.,
                    "USE",
                    &[
                        ("Charger input", MINT),
                        ("Grid export", EXPORT),
                        ("Battery in", STORAGE),
                        ("Curtailed", WARNING),
                    ][..],
                ),
            ] {
                let supply = x == 18.;
                label(p, x, 102., title, 12., DIM);
                value(p, Field::Total, x + 154., 100., 14., PAPER);
                block(p, rect(x, BALANCE_Y, 154., 8.), LINE, 2.);
                for (i, &(name, color)) in rows.iter().enumerate() {
                    let y = 139. + 20. * i as f32;
                    let (mark, field) = if supply {
                        (Mark::Supply(i), Field::Supply(i))
                    } else {
                        (Mark::Use(i), Field::Use(i))
                    };
                    p.spawn((
                        mark,
                        rect(x, BALANCE_Y, 0., 8.),
                        BackgroundColor(color),
                        Pickable::IGNORE,
                    ));
                    block(p, rect(x, y + 5., 7., 7.), color, 2.);
                    label(p, x + 13., y, name, 13., DIM);
                    value(p, field, x + 154., y - 1., 14., PAPER);
                }
            }
            label(p, 31., 199., "PV capacity", 13., DIM);
            value(p, Field::SolarRating, 172., 199., 13., DIM);

            // Break down the mint charger-input row separately. Only a
            // real diagnostic draw gets a third column. No double counting
            // against the utility meter or the vehicle session total.
            p.spawn((
                Node {
                    border_radius: BorderRadius::all(px(8.)),
                    ..rect(18., 221., 328., 49.)
                },
                BackgroundColor(TILE),
                Pickable::IGNORE,
            ))
            .with_children(|strip| {
                for (i, (title, tint)) in [
                    ("To vehicles", MINT),
                    ("Garage test", GOLD),
                    ("Charger losses", PAPER),
                ]
                .into_iter()
                .enumerate()
                {
                    let mut cell = strip.spawn((
                        split_cell(i != 1),
                        BackgroundColor(Color::NONE),
                        Pickable::IGNORE,
                    ));
                    if i == 1 {
                        cell.insert(Mark::TestCell);
                    }
                    cell.with_children(|c| {
                        c.spawn((
                            Text::new(title),
                            face(13.),
                            TextColor(DIM),
                            TextLayout::default().with_no_wrap(),
                            Pickable::IGNORE,
                        ));
                        c.spawn((
                            Field::Charger(i),
                            Name::new(format!("Reading/Energy/Charger({i})")),
                            Text::new(""),
                            face(16.),
                            TextColor(tint),
                            TextLayout::default().with_no_wrap(),
                            Pickable::IGNORE,
                        ));
                    });
                }
            });
            label(p, 18., 275., "Battery", 14., PAPER);
            value(p, Field::Battery, 169., 276., 13., STORAGE);
            value(p, Field::Charge, 346., 275., 14., PAPER);

            block(p, rect(18., 314., 328., 1.), LINE, 0.);
            label(p, 18., 320., "Grid demand", 16., PAPER);
            value(p, Field::Average, 346., 320., 15., GRID);
            block(p, rect(18., BASELINE - 68., 328., 76.), INK, 7.);
            for (i, y) in [BASELINE, BASELINE - 30., BASELINE - 60.]
                .into_iter()
                .enumerate()
            {
                value(p, Field::Axis(i), 56., y - 7., 11., DIM);
                block(p, rect(63., y, 275., 1.), LINE.with_alpha(0.6), 0.);
            }
            for i in 0..COLUMNS {
                p.spawn((
                    Mark::Column(i),
                    Node {
                        border_radius: BorderRadius::all(px(1.5)),
                        ..rect(26., BASELINE, 0., 0.)
                    },
                    Pickable::IGNORE,
                    BackgroundGradient::from(LinearGradient::to_top(vec![
                        ColorStop::new(GRID.with_alpha(0.20), percent(0.)),
                        ColorStop::new(GRID.with_alpha(0.74), percent(96.)),
                        ColorStop::new(GRID, percent(100.)),
                    ])),
                ));
            }
            value(p, Field::Empty, 264., BASELINE - 39., 13., DIM);
            for (i, x) in [82., 216., 346.].into_iter().enumerate() {
                value(p, Field::Time(i), x, BASELINE + 10., 12., DIM);
            }
            label(p, 18., 443., "Peak demand today", 14., DIM);
            value(p, Field::Peak, 346., 442., 15., GOLD);

            block(p, rect(18., 469., 328., 1.), LINE, 0.);
            label(p, 18., 477., "Tariff", 16., PAPER);
            value(p, Field::Tariff, 346., 478., 13., GOLD);
            for (i, (name, rate, amount)) in [
                ("Import", Field::ImportRate, Field::EnergyCost),
                ("Export", Field::ExportRate, Field::ExportCredit),
                ("Daily demand", Field::DemandRate, Field::DemandCost),
            ]
            .into_iter()
            .enumerate()
            {
                let y = 505. + 24. * i as f32;
                label(p, 18., y, name, 14., DIM);
                value(p, rate, 220., y, 14., DIM);
                value(
                    p,
                    amount,
                    346.,
                    y - 1.,
                    15.,
                    if i == 1 { EXPORT } else { PAPER },
                );
            }
            block(p, rect(12., 587., 340., 49.), TILE, 9.);
            label(p, 25., 602., "Net utility today", 15., PAPER);
            value(p, Field::Net, 339., 598., 21., MINT);
        });
}

fn time_label(at: f32) -> String {
    let minutes = at as u32 / 60;
    format!("{:02}:{:02}", minutes / 60 % 24, minutes % 60)
}

fn rate(v: f32, unit: &str) -> String {
    if (v * 100. - (v * 100.).round()).abs() < 0.001 {
        format!("${v:.2}/{unit}")
    } else {
        format!("${v:.3}/{unit}")
    }
}

#[allow(clippy::too_many_arguments, clippy::type_complexity)]
fn refresh(
    energy: Res<EnergyView>,
    profile: Res<PlayerProfile>,
    state: Res<State<AppState>>,
    clock: Res<GameClock>,
    build: Res<BuildState>,
    sites: Res<MultiSiteManager>,
    mut root: Single<(&mut Node, &EnergyPanel)>,
    mut labels: Query<(&Field, &mut Text, &mut TextColor)>,
    mut marks: Query<
        (&Mark, &mut Node, &mut BackgroundColor),
        (Without<EnergyPanel>, Without<Close>),
    >,
    mut buttons: Query<
        (&Interaction, &mut BackgroundColor),
        (Or<(With<Close>, With<PowerControls>)>, Without<Mark>),
    >,
) {
    let playing = *state.get() == AppState::Playing;
    let site = sites.active_site();
    let visible = playing && energy.open && site.is_some();
    let visibility = if visible {
        Display::Flex
    } else {
        Display::None
    };
    if root.0.display != visibility {
        root.0.display = visibility;
    }
    let Some(site) = site else { return };
    if !visible {
        return;
    }
    for (interaction, mut bg) in &mut buttons {
        bg.set_if_neq(BackgroundColor(if *interaction == Interaction::None {
            TILE
        } else {
            LINE
        }));
    }

    let multiplier = profile
        .character
        .map_or(1., CharacterKind::demand_charge_multiplier);
    let r = Readings::from_site(site, clock.game_time, multiplier);
    let display = r.display_power();
    let density = root.1.density;
    let meter = &site.utility_meter;
    let battery = &site.bess_state;
    let tariff = &site.site_energy_config;
    let chart = model::chart(&site.power_history);
    // Warm-up averages can exceed every complete demand window.
    let high = chart
        .kw
        .iter()
        .flatten()
        .copied()
        .fold(meter.peak_demand_kw, f32::max);
    let step = match high {
        x if x > 1000. => 100.,
        x if x > 100. => 20.,
        x if x > 10. => 2.,
        _ => 1.,
    };
    let axis_max = (high / step).ceil().max(1.) * step;
    let loading_tint = match r.loading {
        Some(load) if load >= 1. => WARNING,
        Some(load) if load >= 0.85 => GOLD,
        _ => GRID,
    };
    for (field, mut text, mut color) in &mut labels {
        let value = match *field {
            Field::Status => {
                let (name, tint) = if !site.supply.energized() {
                    ("Supply off", GOLD)
                } else if !build.is_open {
                    ("Closed", DIM)
                } else if clock.is_paused() {
                    ("Paused", GOLD)
                } else {
                    ("Live", MINT)
                };
                color.set_if_neq(TextColor(tint));
                name.into()
            }
            Field::SupplyLabel => {
                let limit = site.supply_limit.label();
                if build.is_open && !limit.is_empty() {
                    color.set_if_neq(TextColor(GOLD));
                    format!("Grid · {limit}")
                } else {
                    color.set_if_neq(TextColor(PAPER));
                    "Grid load".into()
                }
            }
            Field::Load => format!(
                "{:.0} / {:.0} kVA",
                site.grid_import.current_kva, r.limit_kva
            ),
            Field::Percent => {
                color.set_if_neq(TextColor(loading_tint));
                r.loading
                    .map_or_else(|| "—".into(), |f| format!("{:.0}%", 100. * f))
            }
            Field::Total => format!("{:.1} kW", display.total as f32 / 10.),
            Field::Charger(i) => {
                if display.chargers[i] == 0 && r.chargers[i] >= 0.001 {
                    "<0.1 kW".into()
                } else {
                    format!("{:.1} kW", display.chargers[i] as f32 / 10.)
                }
            }
            Field::Supply(i) | Field::Use(i) => {
                let power = if matches!(*field, Field::Supply(_)) {
                    display.supply[i]
                } else {
                    display.uses[i]
                };
                color.set_if_neq(TextColor(if power == 0 { DIM } else { PAPER }));
                if power == 0 && i != 0 {
                    "—".into()
                } else {
                    format!("{:.1}", power as f32 / 10.)
                }
            }
            Field::SolarRating => format!("{:.0} kW", site.grid.total_solar_kw),
            Field::Battery => match site.grid_import.bess_kw {
                _ if site.grid.total_battery_kwh == 0. => "Not installed",
                b if b > 0. => "Discharging",
                b if b < 0. => "Charging",
                _ if battery.soc_percent() <= 100. * battery.reserve_fraction + 0.01 => {
                    "At reserve"
                }
                _ => "Idle",
            }
            .into(),
            Field::Charge => {
                if battery.capacity_kwh > 0. {
                    format!(
                        "{:.0}%   {:.1} / {:.0} kWh",
                        battery.soc_percent(),
                        battery.soc_kwh,
                        battery.capacity_kwh
                    )
                } else {
                    String::new()
                }
            }
            Field::Average => format!(
                "{:.0} min avg   {:.1} kW",
                tariff.demand_window_seconds / 60.,
                meter.current_avg_kw
            ),
            Field::Peak if meter.closing_demand_kw() > meter.peak_demand_kw => {
                format!("{:.1} kW est.", meter.closing_demand_kw())
            }
            Field::Peak => format!("{:.1} kW", meter.peak_demand_kw),
            Field::Axis(i) => {
                if chart.count < 2 {
                    String::new()
                } else {
                    let tick = axis_max * i as f32 / 2.;
                    if tick.fract() > 0. {
                        format!("{tick:.1}")
                    } else {
                        format!("{tick:.0}")
                    }
                }
            }
            Field::Time(i) => match chart.times {
                Some((start, end)) if chart.count >= 2 => {
                    time_label(start + (end - start) * i as f32 / 2.)
                }
                _ => String::new(),
            },
            Field::Empty => {
                if chart.count < 2 {
                    "Waiting for meter readings".into()
                } else {
                    String::new()
                }
            }
            Field::Tariff => {
                let period = tariff.current_tou_period(clock.game_time).display_name();
                if let Some(event) = site.grid_events.active_event {
                    let end = site
                        .grid_events
                        .event_end_time
                        .min(tariff.day_length_game_seconds);
                    format!("{} → {}  ·  {period}", event.name(), time_label(end))
                } else {
                    period.to_owned()
                }
            }
            Field::ImportRate => rate(r.buy_rate, "kWh"),
            Field::ExportRate => rate(r.sell_rate, "kWh"),
            Field::DemandRate => rate(r.daily_demand_rate, "kW"),
            Field::EnergyCost => amount(meter.total_energy_cost),
            Field::ExportCredit => amount(-meter.total_export_revenue),
            Field::DemandCost => amount(meter.closing_demand_charge()),
            Field::Net => amount(r.net_cost),
        };
        if text.0 != value {
            text.0 = value;
        }
    }
    let total = r.supply.iter().sum::<f32>();
    let segment = |left, values: &[f32], i| {
        let scale = if total > 0. { 154. / total } else { 0. };
        rect(
            left + values[..i].iter().sum::<f32>() * scale,
            BALANCE_Y,
            values[i] * scale,
            8.,
        )
    };
    for (mark, mut node, mut color) in &mut marks {
        let updated = match *mark {
            Mark::Load => {
                color.set_if_neq(BackgroundColor(loading_tint));
                rect(
                    18.,
                    LOAD_Y,
                    328. * r.loading.unwrap_or_default().clamp(0., 1.),
                    6.,
                )
            }
            Mark::Charge => rect(
                18.,
                CHARGE_Y,
                328. * (battery.soc_percent() / 100.).clamp(0., 1.),
                6.,
            ),
            Mark::TestCell => split_cell(r.chargers[1] > 0.),
            Mark::Supply(i) => segment(18., &r.supply, i),
            Mark::Use(i) => segment(192., &r.uses, i),
            Mark::Column(i) => {
                if let Some(kw) = chart.kw[i]
                    && chart.count >= 2
                {
                    let width = 275. / chart.count as f32;
                    let height = (60. * kw / axis_max).clamp(1., 60.);
                    rect(
                        63. + width * i as f32,
                        BASELINE - height,
                        width - 1.,
                        height,
                    )
                } else {
                    Node {
                        display: Display::None,
                        ..default()
                    }
                }
            }
        };
        node.set_if_neq(layout::scaled(updated, density));
    }
}
