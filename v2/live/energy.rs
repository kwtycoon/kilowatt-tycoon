//! The meter dashboard is a view into the same dispatch as the 3D lines.
//! It keeps sampling the active site when closed, including in the 2D view.
use super::management::{EnergyButton, EnergyView, PowerControls};
use bevy::{
    prelude::*,
    ui::{FocusPolicy, UiSystems},
};
use kilowatt_tycoon::{
    resources::{BuildState, GameClock, MultiSiteManager},
    states::AppState,
};

mod model;
use model::{COLUMNS, History, Readings};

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
pub(super) struct EnergyPanel;

#[derive(Component)]
struct Close;

#[derive(Component, Copy, Clone)]
enum Field {
    Status,
    Load,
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
}

pub(super) fn install(app: &mut App) {
    app.add_systems(Startup, mount)
        .add_systems(PostUpdate, refresh.before(UiSystems::Prepare));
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

fn mount(mut commands: Commands, server: Res<AssetServer>) {
    let font = server.load("kw://v2/art/Lato-Bold.ttf");
    let face = |size| TextFont {
        font: font.clone(),
        font_size: size,
        ..default()
    };
    // The core's UiScale uses a minimum 1600 x 900 design space.
    commands
        .spawn((
            EnergyPanel,
            Name::new("Energy dashboard"),
            GlobalZIndex(400),
            Node {
                position_type: PositionType::Absolute,
                top: px(170.),
                right: px(16.),
                width: px(366.),
                height: px(650.),
                display: Display::None,
                border: UiRect::all(px(1.)),
                ..default()
            },
            BackgroundColor(PANEL),
            BorderColor::all(LINE),
            BorderRadius::all(px(13.)),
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
                    n,
                    BackgroundColor(color),
                    BorderRadius::all(px(radius)),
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
                    TextLayout::new_with_no_wrap(),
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
                        Text::new(""),
                        face(size),
                        TextColor(color),
                        TextLayout::new_with_no_wrap(),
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
                Node {
                    justify_content: JustifyContent::Center,
                    align_items: AlignItems::Center,
                    ..rect(138., 10., 86., 32.)
                },
                BackgroundColor(TILE),
                BorderRadius::all(px(7.)),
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
                Close,
                Node {
                    justify_content: JustifyContent::Center,
                    align_items: AlignItems::Center,
                    ..rect(311., 10., 36., 32.)
                },
                BackgroundColor(TILE),
                BorderRadius::all(px(7.)),
            ))
            .with_child((
                Text::new("×"),
                face(22.),
                TextColor(PAPER),
                Pickable::IGNORE,
            ));

            block(p, rect(0., 52., 364., 1.), LINE, 0.);
            label(p, 18., 68., "Grid load", 16., PAPER);
            value(p, Field::Load, 278., 69., 14., DIM);
            value(p, Field::Percent, 346., 64., 20., GRID);
            for (y, mark) in [(94., Mark::Load), (260., Mark::Charge)] {
                block(p, rect(18., y, 328., 6.), LINE, 3.);
                p.spawn((
                    mark,
                    rect(18., y, 0., 6.),
                    BackgroundColor(STORAGE),
                    BorderRadius::all(px(3.)),
                    Pickable::IGNORE,
                ));
            }

            // Both power bars share a scale. The two lists are the complete
            // incoming and outgoing sides of the same instantaneous balance.
            for (x, title, rows) in [
                (
                    18.,
                    "SUPPLY   /   kW",
                    &[
                        ("Grid import", GRID),
                        ("Solar", GOLD),
                        ("Battery out", STORAGE),
                    ][..],
                ),
                (
                    192.,
                    "USE   /   kW",
                    &[
                        ("EV charging", MINT),
                        ("Grid export", EXPORT),
                        ("Battery in", STORAGE),
                        ("Curtailed", WARNING),
                    ][..],
                ),
            ] {
                let supply = x == 18.;
                label(p, x, 114., title, 12., DIM);
                block(p, rect(x, 135., 154., 9.), LINE, 2.);
                for (i, &(name, color)) in rows.iter().enumerate() {
                    let y = 151. + 20. * i as f32;
                    let (mark, field) = if supply {
                        (Mark::Supply(i), Field::Supply(i))
                    } else {
                        (Mark::Use(i), Field::Use(i))
                    };
                    p.spawn((
                        mark,
                        rect(x, 135., 0., 9.),
                        BackgroundColor(color),
                        Pickable::IGNORE,
                    ));
                    block(p, rect(x, y + 5., 7., 7.), color, 2.);
                    label(p, x + 13., y, name, 13., DIM);
                    value(p, field, x + 154., y - 1., 14., PAPER);
                }
            }
            label(p, 31., 211., "PV capacity", 13., DIM);
            value(p, Field::SolarRating, 172., 211., 13., DIM);
            label(p, 18., 237., "Battery", 14., PAPER);
            value(p, Field::Battery, 169., 238., 13., STORAGE);
            value(p, Field::Charge, 346., 237., 14., PAPER);

            block(p, rect(18., 280., 328., 1.), LINE, 0.);
            label(p, 18., 294., "Grid demand", 16., PAPER);
            value(p, Field::Average, 346., 294., 15., GRID);
            block(p, rect(18., 322., 328., 76.), INK, 7.);
            for (i, y) in [390., 360., 330.].into_iter().enumerate() {
                value(p, Field::Axis(i), 56., y - 7., 11., DIM);
                block(p, rect(63., y, 275., 1.), LINE.with_alpha(0.6), 0.);
            }
            for i in 0..COLUMNS {
                p.spawn((
                    Mark::Column(i),
                    rect(26., 390., 0., 0.),
                    Pickable::IGNORE,
                    BackgroundGradient::from(LinearGradient::to_top(vec![
                        ColorStop::new(GRID.with_alpha(0.20), percent(0.)),
                        ColorStop::new(GRID.with_alpha(0.74), percent(96.)),
                        ColorStop::new(GRID, percent(100.)),
                    ])),
                    BorderRadius::all(px(1.5)),
                ));
            }
            value(p, Field::Empty, 264., 351., 13., DIM);
            for (i, x) in [82., 216., 346.].into_iter().enumerate() {
                value(p, Field::Time(i), x, 400., 12., DIM);
            }
            label(p, 18., 424., "Peak demand today", 14., DIM);
            value(p, Field::Peak, 346., 423., 15., GOLD);

            block(p, rect(18., 455., 328., 1.), LINE, 0.);
            label(p, 18., 469., "Tariff", 16., PAPER);
            value(p, Field::Tariff, 346., 470., 14., GOLD);
            for (i, (name, rate, amount)) in [
                ("Import", Field::ImportRate, Field::EnergyCost),
                ("Export", Field::ExportRate, Field::ExportCredit),
                ("Daily demand", Field::DemandRate, Field::DemandCost),
            ]
            .into_iter()
            .enumerate()
            {
                let y = 501. + 26. * i as f32;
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

fn amount(v: f32) -> String {
    let sign = if v <= -0.005 { "−" } else { "" };
    format!("{sign}${:.2}", v.abs())
}

#[allow(clippy::too_many_arguments, clippy::type_complexity)]
fn refresh(
    energy: Res<EnergyView>,
    state: Res<State<AppState>>,
    clock: Res<GameClock>,
    build: Res<BuildState>,
    sites: Res<MultiSiteManager>,
    mut history: Local<History>,
    mut root: Single<&mut Node, With<EnergyPanel>>,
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
    let display = if visible {
        Display::Flex
    } else {
        Display::None
    };
    if root.display != display {
        root.display = display;
    }
    if !matches!(state.get(), AppState::Playing | AppState::Paused) {
        *history = History::default();
    }
    let Some(site) = site else { return };
    if playing && build.is_open && !clock.is_paused() {
        history.record(&clock, site);
    }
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

    let r = Readings::from_site(site, clock.game_time);
    let meter = &site.utility_meter;
    let battery = &site.bess_state;
    let tariff = &site.site_energy_config;
    let chart = history.chart(site.id);
    let step = match meter.peak_demand_kw {
        x if x > 1000. => 100.,
        x if x > 100. => 20.,
        x if x > 10. => 2.,
        _ => 1.,
    };
    let axis_max = (meter.peak_demand_kw / step).ceil().max(1.) * step;
    let loading_tint = match r.loading {
        Some(load) if load >= 1. => WARNING,
        Some(load) if load >= 0.85 => GOLD,
        _ => GRID,
    };
    for (field, mut text, mut color) in &mut labels {
        let value = match *field {
            Field::Status => {
                let (name, tint) = if !build.is_open {
                    ("Closed", DIM)
                } else if clock.is_paused() {
                    ("Paused", GOLD)
                } else {
                    ("Live", MINT)
                };
                color.set_if_neq(TextColor(tint));
                name.into()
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
            Field::Supply(i) => format!("{:.1}", r.supply[i]),
            Field::Use(i) => format!("{:.1}", r.uses[i]),
            Field::SolarRating => format!("{:.0} kW", site.grid.total_solar_kw),
            Field::Battery => match site.grid_import.bess_kw {
                _ if site.grid.total_battery_kwh == 0. => "Not installed",
                b if b > 0. => "Discharging",
                b if b < 0. => "Charging",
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
                    format!("{}   ·   {period}", event.name())
                } else {
                    period.to_owned()
                }
            }
            Field::ImportRate => rate(r.buy_rate, "kWh"),
            Field::ExportRate => rate(r.sell_rate, "kWh"),
            Field::DemandRate => r
                .daily_demand_rate
                .map_or_else(String::new, |v| rate(v, "kW")),
            Field::EnergyCost => amount(meter.total_energy_cost),
            Field::ExportCredit => amount(-meter.total_export_revenue),
            Field::DemandCost => amount(meter.demand_charge),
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
            135.,
            values[i] * scale,
            9.,
        )
    };
    for (mark, mut node, mut color) in &mut marks {
        let updated = match *mark {
            Mark::Load => {
                color.set_if_neq(BackgroundColor(loading_tint));
                rect(
                    18.,
                    94.,
                    328. * r.loading.unwrap_or_default().clamp(0., 1.),
                    6.,
                )
            }
            Mark::Charge => rect(18., 260., 328. * battery.soc_percent() / 100., 6.),
            Mark::Supply(i) => segment(18., &r.supply, i),
            Mark::Use(i) => segment(192., &r.uses, i),
            Mark::Column(i) => {
                if let Some(kw) = chart.kw[i]
                    && chart.count >= 2
                {
                    let width = 275. / chart.count as f32;
                    let height = (60. * kw / axis_max).clamp(1., 60.);
                    rect(63. + width * i as f32, 390. - height, width - 1., height)
                } else {
                    Node {
                        display: Display::None,
                        ..default()
                    }
                }
            }
        };
        node.set_if_neq(updated);
    }
}
