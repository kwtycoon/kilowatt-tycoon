//! Keep the section heading, Back action and real secondary tabs in reach
//! while the contents of a long management panel scroll underneath them.
use super::{ViewMode, deck, management::EnergyView};
use bevy::{
    prelude::*,
    ui::{FocusPolicy, UiGlobalTransform, UiSystems},
};
use kilowatt_tycoon::ui::input::{Button, Interaction};
use kilowatt_tycoon::{
    resources::{BuildState, BuildTool, SelectedChargerEntity},
    systems::{
        GameSystemSet, build_keyboard_shortcuts, build_placement_system, world_input_enabled,
    },
    ui::{self, SecondaryNav as Tab},
};

#[derive(Component)]
struct Header;
#[derive(Component)]
struct Heading;
#[derive(Component)]
struct Access;
#[derive(Component)]
struct ManageBack;

pub(super) fn install(app: &mut App) {
    app.add_systems(
        Update,
        open_tool
            .in_set(GameSystemSet::BuildInput)
            .after(build_keyboard_shortcuts)
            .before(build_placement_system)
            .before(GameSystemSet::UiUpdate)
            .run_if(world_input_enabled)
            .run_if(build_key),
    )
    .add_systems(
        PostUpdate,
        reveal_tool
            .after(UiSystems::Layout)
            .run_if(world_input_enabled)
            .run_if(build_key),
    )
    .add_systems(
        PostUpdate,
        (mount, pin, labels)
            .chain()
            .after(deck::layout)
            .after(super::hud::controls)
            .before(UiSystems::Prepare),
    );
}

fn build_key(keys: Res<ButtonInput<KeyCode>>) -> bool {
    use KeyCode::*;
    keys.any_just_pressed([
        Digit1, Digit2, Digit3, Digit4, Digit5, Digit6, Digit7, Digit8, Digit9, Digit0, Minus,
        KeyX, Backspace,
    ])
}

// Read the actual selection from the core shortcut handler. This preserves
// its precedence when several keys arrive on the same frame.
fn open_tool(
    mut mode: ResMut<ViewMode>,
    mut nav: ResMut<ui::NavigationState>,
    mut build: ResMut<BuildState>,
    mut selected: ResMut<SelectedChargerEntity>,
    mut energy: ResMut<EnergyView>,
) {
    if (!mode.compact && !mode.flat) || build.selected_tool == BuildTool::Select {
        return;
    }
    if mode.photo.is_some() {
        // The HUD is suppressed in photo mode. Don't arm a hidden tool.
        deck::cancel_tool(&mut build);
        return;
    }
    let Some(tab) = Tab::for_tool(build.selected_tool) else {
        return;
    };
    build.is_dragging = false;
    build.last_placed_tile = None;
    // Classic has a permanent sidebar. It should show the chosen tool too.
    mode.drawer = !mode.flat;
    mode.locations = false;
    mode.manage = false;
    mode.confirm_rental = None;
    mode.view_controls = false;
    mode.follow.enabled = false;
    energy.open = false;
    selected.0 = None;
    if nav.secondary != tab {
        nav.set_secondary(tab);
    }
}

// Keyboard selection can land below the fold on short windows. Measure
// after the new page has a layout, then scroll just enough to show its row.
fn reveal_tool(
    mode: Res<ViewMode>,
    build: Res<BuildState>,
    sidebar: Single<
        (&ComputedNode, &UiGlobalTransform, &mut ScrollPosition),
        With<ui::SidebarRoot>,
    >,
    buttons: Query<(&ui::BuildToolButton, &ComputedNode, &UiGlobalTransform)>,
) {
    if !mode.compact || !mode.drawer || mode.photo.is_some() {
        return;
    }
    let Some((_, row, transform)) = buttons
        .iter()
        .find(|(button, row, _)| button.tool == build.selected_tool && row.size().y > 0.)
    else {
        return;
    };
    let (panel, center, mut scroll) = sidebar.into_inner();
    let scale = panel.inverse_scale_factor();
    let limit = ((panel.size().y - row.size().y) * 0.5 - 6. / scale).max(0.);
    let offset = transform.translation.y - center.translation.y;
    if offset.abs() > limit {
        scroll.y = (panel.scroll_position.y + offset - offset.clamp(-limit, limit)).max(0.) * scale;
    }
}

fn mount(
    mut commands: Commands,
    assets: Res<AssetServer>,
    roots: Query<Entity, Added<ui::MiddleAreaRoot>>,
) {
    for parent in &roots {
        commands.entity(parent).with_children(|row| {
            row.spawn((
                Header,
                Node {
                    border_radius: BorderRadius::top(px(15)),
                    display: Display::None,
                    position_type: PositionType::Absolute,
                    left: px(0),
                    top: px(0),
                    flex_direction: FlexDirection::Column,
                    width: px(380),
                    height: px(104),
                    padding: UiRect::axes(px(14), px(11)),
                    row_gap: px(10),
                    border: UiRect::all(px(1)),
                    ..default()
                },
                FocusPolicy::Block,
                Interaction::None,
                BackgroundColor(Color::srgb_u8(10, 22, 36)),
                BorderColor::all(Color::srgb_u8(47, 68, 88)),
            ))
            .with_children(|header| {
                header
                    .spawn(Node {
                        width: percent(100),
                        height: px(36),
                        align_items: AlignItems::Center,
                        justify_content: JustifyContent::SpaceBetween,
                        ..default()
                    })
                    .with_children(|title| {
                        title
                            .spawn((
                                Button,
                                ManageBack,
                                deck::Action::BackToManage,
                                Name::new("Back to Manage"),
                                Node {
                                    border_radius: BorderRadius::all(px(9)),
                                    width: px(34),
                                    height: px(34),
                                    margin: UiRect::right(px(9)),
                                    justify_content: JustifyContent::Center,
                                    align_items: AlignItems::Center,
                                    ..default()
                                },
                                BackgroundColor(Color::srgb_u8(30, 46, 63)),
                            ))
                            .with_child((
                                ImageNode::new(assets.load("kw://v2/art/icons/prev.png")),
                                Node {
                                    width: px(20),
                                    height: px(20),
                                    ..default()
                                },
                                Pickable::IGNORE,
                            ));
                        title.spawn((
                            Heading,
                            Node {
                                margin: UiRect::right(Val::Auto),
                                ..default()
                            },
                            Text::default(),
                            TextFont {
                                font: assets.load("kw://v2/art/Lato-Bold.ttf").into(),
                                font_size: FontSize::Px(23.),
                                ..default()
                            },
                            TextColor(Color::srgb_u8(243, 248, 251)),
                            Pickable::IGNORE,
                        ));
                        title.spawn((
                            Access,
                            Text::default(),
                            TextFont {
                                font: assets.load("kw://v2/art/Lato-Bold.ttf").into(),
                                font_size: FontSize::Px(15.),
                                ..default()
                            },
                            TextColor(Color::srgb_u8(255, 202, 79)),
                            Pickable::IGNORE,
                        ));
                        title
                            .spawn((
                                Button,
                                ui::LeaderboardButton,
                                deck::Action::Leaders,
                                Name::new("Leaderboard"),
                                Node {
                                    border_radius: BorderRadius::all(px(9)),
                                    display: Display::None,
                                    height: px(34),
                                    align_items: AlignItems::Center,
                                    padding: UiRect::horizontal(px(10)),
                                    column_gap: px(6),
                                    margin: UiRect::right(px(8)),
                                    ..default()
                                },
                                BackgroundColor(Color::NONE),
                            ))
                            .with_children(|b| {
                                b.spawn((
                                    ImageNode::new(assets.load("kw://v2/art/icons/trophy.png"))
                                        .with_color(Color::srgb_u8(255, 202, 79)),
                                    Node {
                                        width: px(16),
                                        height: px(16),
                                        ..default()
                                    },
                                    Pickable::IGNORE,
                                ));
                                b.spawn((
                                    Text::new("Leaderboard"),
                                    TextFont {
                                        font: assets.load("kw://v2/art/Lato-Bold.ttf").into(),
                                        font_size: FontSize::Px(14.),
                                        ..default()
                                    },
                                    TextColor(Color::srgb_u8(229, 240, 249)),
                                    Pickable::IGNORE,
                                ));
                            });
                        title
                            .spawn((
                                Button,
                                deck::Action::Close,
                                Node {
                                    border_radius: BorderRadius::all(px(9)),
                                    width: px(34),
                                    height: px(34),
                                    justify_content: JustifyContent::Center,
                                    align_items: AlignItems::Center,
                                    ..default()
                                },
                                BackgroundColor(Color::srgb_u8(30, 46, 63)),
                                Name::new("Close station panel"),
                            ))
                            .with_child((
                                ImageNode::new(assets.load("kw://v2/art/icons/close.png")),
                                Node {
                                    width: px(22),
                                    height: px(22),
                                    ..default()
                                },
                                Pickable::IGNORE,
                            ));
                    });
            });
        });
    }
}

#[allow(clippy::too_many_arguments)]
fn pin(
    session: Option<Res<kilowatt_tycoon::network::Session>>,
    mut commands: Commands,
    mode: Res<ViewMode>,
    nav: Res<ui::NavigationState>,
    mut prev: Local<Option<Tab>>,
    header: Single<Entity, With<Header>>,
    board: Single<Entity, (With<ui::LeaderboardButton>, With<deck::Action>)>,
    back: Single<Entity, With<ManageBack>>,
    side: Single<Entity, With<ui::SidebarRoot>>,
    tabs: Single<(Entity, &ChildOf), With<ui::SecondaryTabRow>>,
    mut nodes: Query<(&mut Node, Option<&mut ScrollPosition>)>,
    mut heading: Single<&mut Text, With<Heading>>,
    mut access: Single<&mut Text, (With<Access>, Without<Heading>)>,
) {
    let (row, parent) = *tabs;
    let visible = mode.compact && mode.drawer && nav.secondary != Tab::Upgrades;
    let reports = matches!(nav.secondary, Tab::StatsSummary | Tab::StatsPower);
    let build = nav.primary == ui::PrimaryNav::Build;
    let has_tabs = build || reports;
    let height = px(if has_tabs { 104 } else { 60 });
    let (mut title, ..) = nodes.get_mut(*header).unwrap();
    title.height = height;
    title.display = if visible {
        Display::Flex
    } else {
        Display::None
    };
    // Operations and settings each have one destination in Manage.
    // The classic sidebar still owns its full tab set when switching to 2D.
    nodes.get_mut(row).unwrap().0.display =
        if mode.compact && !has_tabs || nav.secondary == Tab::Upgrades {
            Display::None
        } else {
            Display::Flex
        };
    let (mut body, scroll) = nodes.get_mut(*side).unwrap();
    if mode.compact {
        if parent.parent() != *header {
            commands.entity(*header).add_child(row);
        }
        body.width = px(380);
        body.margin.top = height;
        body.border_radius = BorderRadius::bottom(px(15));
    } else {
        if parent.parent() != *side {
            commands.entity(*side).insert_children(0, &[row]);
        }
        body.width = px(340);
        body.margin.top = px(0);
        body.border_radius = BorderRadius::ZERO;
    }
    if !visible {
        *prev = None;
        return;
    }
    if *prev != Some(nav.secondary) {
        if let Some(mut scroll) = scroll {
            *scroll = ScrollPosition::default();
        }
        *prev = Some(nav.secondary);
    }
    let title = match nav.secondary {
        Tab::BuildChargers | Tab::BuildInfra | Tab::BuildAmenities | Tab::BuildSecurity => {
            "Build station"
        }
        Tab::StatsSummary | Tab::StatsPower => "Reports",
        Tab::RentLocations => "Sites",
        tab => tab.display_name(),
    };
    nodes.get_mut(*board).unwrap().0.display = if reports && session.is_none() {
        Display::Flex
    } else {
        Display::None
    };
    nodes.get_mut(*back).unwrap().0.display = if build { Display::None } else { Display::Flex };
    if heading.0 != title {
        heading.0 = title.into();
    }
    let hint = if build || nav.primary == ui::PrimaryNav::Strategy {
        ui::station_restriction(session.as_deref()).unwrap_or_default()
    } else {
        ""
    };
    if access.0 != hint {
        access.0 = hint.into();
    }
}

fn labels(
    mode: Res<ViewMode>,
    tabs: Query<&Children, With<ui::SecondaryTabButton>>,
    mut headings: Query<&mut Node, With<ui::SidebarHeading>>,
    mut fields: Query<&mut TextFont>,
) {
    // In 3D the drawer already names the page above the content.
    let display = if mode.compact {
        Display::None
    } else {
        Display::Flex
    };
    for mut heading in &mut headings {
        if heading.display != display {
            heading.display = display;
        }
    }
    let size = if mode.compact { 14.5 } else { 13. };
    for children in &tabs {
        for child in children.iter() {
            if let Ok(mut font) = fields.get_mut(child)
                && font.font_size != FontSize::Px(size)
            {
                font.font_size = FontSize::Px(size);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use kilowatt_tycoon::resources::SiteArchetype;

    #[test]
    fn shortcuts_reveal_the_core_selection_and_leave_no_hidden_tools() {
        use BuildTool::*;
        use KeyCode::{Backspace, Digit0, Digit3, Digit5, Digit8, Digit9, KeyX, Minus};
        let mut app = App::new();
        app.insert_resource(ViewMode {
            compact: true,
            locations: true,
            confirm_rental: Some(SiteArchetype::ParkingLot),
            ..default()
        })
        .insert_resource(BuildState {
            is_open: true,
            is_dragging: true,
            last_placed_tile: Some((1, 2)),
            ..default()
        })
        .insert_resource(SelectedChargerEntity(Some(Entity::PLACEHOLDER)))
        .insert_resource(EnergyView { open: true })
        .init_resource::<ui::NavigationState>()
        .add_systems(
            Update,
            (
                build_keyboard_shortcuts.run_if(world_input_enabled),
                open_tool.run_if(build_key).run_if(world_input_enabled),
            )
                .chain(),
        );
        let press = |app: &mut App, key| {
            let mut keys = ButtonInput::<KeyCode>::default();
            keys.press(key);
            app.insert_resource(keys);
            app.update();
        };
        for (key, tool, page) in [
            (Digit3, ChargerDCFC150, Tab::BuildChargers),
            (Digit5, Transformer500kVA, Tab::BuildInfra),
            (Digit0, BatteryStorage, Tab::BuildInfra),
            (Minus, Sell, Tab::BuildChargers),
            (Digit9, PhotovoltaicCanopy, Tab::BuildInfra),
            (KeyX, Sell, Tab::BuildChargers),
            (Digit8, SolarCanopy, Tab::BuildInfra),
            (Backspace, Sell, Tab::BuildChargers),
        ] {
            press(&mut app, key);
            let mode = app.world().resource::<ViewMode>();
            assert!(mode.drawer && !mode.locations && mode.confirm_rental.is_none());
            let build = app.world().resource::<BuildState>();
            assert_eq!(build.selected_tool, tool);
            assert!(build.is_open && !build.is_dragging && build.last_placed_tile.is_none());
            assert_eq!(
                app.world().resource::<ui::NavigationState>().secondary,
                page
            );
        }
        assert!(!app.world().resource::<EnergyView>().open);
        assert!(app.world().resource::<SelectedChargerEntity>().0.is_none());
        let modal = app.world_mut().spawn(ui::LedgerModalUI).id();
        press(&mut app, Digit5);
        assert_eq!(app.world().resource::<BuildState>().selected_tool, Sell);
        assert_eq!(
            app.world().resource::<ui::NavigationState>().secondary,
            Tab::BuildChargers
        );
        app.world_mut().despawn(modal);
        app.world_mut().resource_mut::<ViewMode>().photo = Some(default());
        press(&mut app, Digit5);
        assert_eq!(
            app.world().resource::<BuildState>().selected_tool,
            BuildTool::Select
        );
        app.insert_resource(ViewMode {
            flat: true,
            ..default()
        });
        press(&mut app, Digit5);
        assert_eq!(
            app.world().resource::<BuildState>().selected_tool,
            Transformer500kVA
        );
        assert!(!app.world().resource::<ViewMode>().drawer);
        assert_eq!(
            app.world().resource::<ui::NavigationState>().secondary,
            Tab::BuildInfra
        );
    }
}
