use bevy::prelude::*;

use crate::states::day_end::DayEndModalContainer;
use crate::states::day_end::report::DayEndReport;
use crate::states::day_end::sections::{
    spawn_avatar_section, spawn_badge_section, spawn_header_section, spawn_kpi_area,
    spawn_kpi_header,
};
use crate::states::{DayEndScrollBody, DayEndUI};

/// Spawn the day-end overlay, modal shell, and all content sections.
///
/// Reads the precomputed [`DayEndReport`] resource and delegates to
/// per-section spawner functions so each section is independently testable.
pub(crate) fn spawn_day_end_ui(
    mut commands: Commands,
    report: Res<DayEndReport>,
    visits: Res<crate::returns::ReturnVisits>,
    week: Res<crate::weekly::Weekly>,
    custom: Option<Res<super::CustomSummaryUi>>,
) {
    if custom.is_some() {
        return;
    }
    commands
        .spawn((
            DayEndUI,
            Node {
                width: Val::Percent(100.0),
                height: Val::Percent(100.0),
                position_type: PositionType::Absolute,
                justify_content: JustifyContent::Center,
                align_items: AlignItems::Center,
                ..default()
            },
            BackgroundColor(Color::srgba(0.0, 0.0, 0.0, 0.7)),
            GlobalZIndex(1000),
        ))
        .with_children(|overlay| {
            overlay
                .spawn((
                    DayEndModalContainer,
                    Node {
                        border_radius: BorderRadius::all(Val::Px(12.0)),
                        width: Val::Px(480.0),
                        max_height: Val::Percent(85.0),
                        flex_direction: FlexDirection::Column,
                        ..default()
                    },
                    BackgroundColor(Color::srgb(0.12, 0.14, 0.18)),
                    BorderColor::all(Color::srgb(0.3, 0.35, 0.4)),
                ))
                .with_children(|modal_outer| {
                    // Scrollable body
                    modal_outer
                        .spawn((
                            DayEndScrollBody,
                            Node {
                                width: Val::Percent(100.0),
                                flex_direction: FlexDirection::Column,
                                flex_grow: 1.0,
                                overflow: Overflow::scroll_y(),
                                ..default()
                            },
                            ScrollPosition::default(),
                        ))
                        .with_children(|scroll_outer| {
                            scroll_outer
                                .spawn(Node {
                                    width: Val::Percent(100.0),
                                    flex_direction: FlexDirection::Column,
                                    padding: UiRect::all(Val::Px(24.0)),
                                    row_gap: Val::Px(12.0),
                                    ..default()
                                })
                                .with_children(|modal| {
                                    spawn_header_section(modal, &report);
                                    let headline = if week.active() {
                                        Some(week.outcome())
                                    } else {
                                        visits.report()
                                    };
                                    if let Some(line) = headline {
                                        modal.spawn((
                                            Text::new(crate::save::classic::plain(&line)),
                                            TextFont {
                                                font_size: FontSize::Px(16.),
                                                ..default()
                                            },
                                            TextColor(Color::srgb_u8(116, 233, 176)),
                                        ));
                                    }
                                    spawn_avatar_section(modal, &report);
                                    spawn_kpi_header(modal);
                                    spawn_kpi_area(modal, &report);
                                    spawn_badge_section(modal, &report);
                                });
                        });

                    // Button footer (pinned outside scroll)
                    spawn_button_footer(modal_outer);
                });
        });
}

fn spawn_button_footer(parent: &mut bevy::ecs::hierarchy::ChildSpawnerCommands) {
    parent.spawn((
        crate::save::classic::ReportActions,
        Node {
            width: percent(100),
            flex_direction: FlexDirection::Column,
            align_items: AlignItems::Center,
            row_gap: px(8),
            padding: UiRect::all(px(12)),
            border: UiRect::top(px(1)),
            flex_shrink: 0.,
            ..default()
        },
        BorderColor::all(Color::srgb(0.3, 0.35, 0.4)),
    ));
}
