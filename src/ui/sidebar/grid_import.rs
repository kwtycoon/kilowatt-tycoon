//! The operator can limit purchases at the site meter for one demand
//! window. Only a confirmed station observation changes the readings.
use super::{NavigationState, SecondaryNav, colors};
use crate::{
    network::{Action, Displayed},
    resources::SiteId,
    ui::{
        StationInput,
        input::{Button, Interaction},
        station_restriction,
    },
};
use bevy::{ecs::hierarchy::ChildSpawnerCommands, prelude::*};
use kwt_server::{HZ, Input, PowerConstraint};

const WINDOW: u64 = 15 * 60 * HZ;

#[derive(Component)]
struct Panel;

#[derive(Component)]
struct Readout;

#[derive(Component)]
enum Preset {
    Import(Option<f32>),
    MainBreaker { open: bool },
}

fn button(row: &mut ChildSpawnerCommands, preset: Preset, name: String, label: &str) {
    row.spawn((
        preset,
        Button,
        Name::new(name),
        Node {
            display: Display::None,
            min_height: px(32),
            flex_grow: 1.,
            justify_content: JustifyContent::Center,
            align_items: AlignItems::Center,
            border_radius: BorderRadius::all(px(5)),
            ..default()
        },
        BackgroundColor(colors::BUTTON_NORMAL),
    ))
    .with_child((
        Text::new(label),
        TextFont {
            font_size: FontSize::Px(12.),
            ..default()
        },
        TextColor(colors::TEXT_PRIMARY),
        Pickable::IGNORE,
    ));
}

pub(super) fn spawn(parent: &mut ChildSpawnerCommands) {
    parent
        .spawn((
            Panel,
            Node {
                display: Display::None,
                flex_direction: FlexDirection::Column,
                row_gap: px(5),
                ..default()
            },
        ))
        .with_children(|panel| {
            panel.spawn((
                Readout,
                Name::new("Grid import limits"),
                Text::default(),
                TextFont {
                    font_size: FontSize::Px(13.),
                    ..default()
                },
                TextColor(colors::TEXT_PRIMARY),
            ));
            panel
                .spawn(Node {
                    column_gap: px(4),
                    ..default()
                })
                .with_children(|row| {
                    for cap in [Some(25.), Some(50.), Some(100.), None] {
                        let label = cap.map_or_else(|| "Clear".into(), |kw| format!("{kw} kW"));
                        button(
                            row,
                            Preset::Import(cap),
                            format!("Grid import {label}"),
                            &label,
                        );
                    }
                });
            // Separate, fixed intents prevent a queued click on Open from
            // becoming a Close after another controller changes the handle.
            button(
                panel,
                Preset::MainBreaker { open: true },
                "Open main breaker".into(),
                "Open main breaker   ·   Cut all chargers",
            );
            button(
                panel,
                Preset::MainBreaker { open: false },
                "Close main breaker".into(),
                "Close main breaker   ·   Restore supply",
            );
        });
}

fn describe(limit: Option<PowerConstraint>, tick: u64) -> String {
    let Some(limit) = limit else {
        return "None".into();
    };
    let mut text = format!("{} kW", limit.kw);
    if let Some(end) = limit.until {
        let seconds = end.saturating_sub(tick).div_ceil(HZ);
        text.push_str(&format!("   {}:{:02} left", seconds / 60, seconds % 60));
    }
    text
}

pub(super) fn install(app: &mut App) {
    app.add_systems(
        Update,
        update
            .in_set(crate::systems::GameSystemSet::UiUpdate)
            .run_if(crate::states::is_game_visible),
    );
}

fn update(
    mut input: StationInput,
    displayed: Option<Res<Displayed>>,
    nav: Res<NavigationState>,
    mut panels: Query<&mut Node, With<Panel>>,
    mut readings: Query<&mut Text, With<Readout>>,
    mut buttons: Query<(&Preset, Ref<Interaction>, &mut Node), Without<Panel>>,
) {
    let site = displayed
        .as_deref()
        .filter(|_| input.shared())
        .map(|d| &d.0);
    for mut panel in &mut panels {
        panel.display = if site.is_some() {
            Display::Flex
        } else {
            Display::None
        };
    }
    let Some(site) = site else { return };
    if nav.secondary != SecondaryNav::StrategyPower {
        return;
    }
    let restriction = station_restriction(input.session());
    let limits = site.import_limits;
    let label = format!(
        "Grid import   {:.1} kW   ·   {}\nUtility   {}\nOperator   {}\nMain breaker   {}",
        site.grid.current_kw,
        restriction.unwrap_or("15 min presets"),
        describe(limits.utility, site.tick),
        describe(limits.operator, site.tick),
        if site.main_breaker_open {
            "Open   ·   All chargers off"
        } else {
            "Closed"
        },
    );
    for mut reading in &mut readings {
        if reading.0 != label {
            reading.0.clone_from(&label);
        }
    }
    for (preset, interaction, mut node) in &mut buttons {
        let enabled = restriction.is_none()
            && match *preset {
                Preset::Import(kw) => kw.is_some() || limits.operator.is_some(),
                Preset::MainBreaker { open } => {
                    open != site.main_breaker_open && !site.outlets.is_empty()
                }
            };
        let offered = node.display != Display::None;
        node.display = if enabled {
            Display::Flex
        } else {
            Display::None
        };
        if enabled && offered && interaction.is_changed() && *interaction == Interaction::Pressed {
            let command = match *preset {
                Preset::Import(kw) => Input::Import {
                    kw,
                    until: kw.map(|_| site.tick.saturating_add(WINDOW)),
                },
                Preset::MainBreaker { open } => Input::MainBreaker { open },
            };
            let _ = input.act(SiteId(site.id), Action::Operate { input: command });
        }
    }
}
