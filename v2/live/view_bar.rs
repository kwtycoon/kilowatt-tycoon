//! Camera actions stay together. The common station actions remain visible
//! while less frequent view commands live in a single keyboard-aware panel.
use super::{Orbit, Scene, ViewMode, management, photo};
use bevy::{ecs::hierarchy::ChildSpawnerCommands, prelude::*, ui::FocusPolicy};
use kilowatt_tycoon::ui::input::{Button, Interaction};
use kilowatt_tycoon::{
    components::{BelongsToSite, Charger},
    resources::*,
    states::{AppState, SetupStep},
    systems::world_input_enabled,
};

#[derive(Component, Clone, Copy, PartialEq, Eq)]
pub(super) enum Lens {
    Energy,
    Hero,
    Menu,
    Toggle,
    Return,
    Camera,
    Close,
    Photo,
    Operator,
    Follow,
    Next,
    Stop,
    Fit,
    Row,
    Neighborhood,
    Workshop,
    Closer,
    Wider,
    Left,
    Right,
}
#[derive(Component, PartialEq, Eq)]
pub(super) enum Toolbar {
    Actions,
    Camera,
    Return,
}

const PAPER: Color = Color::srgb_u8(236, 242, 251);
const GOLD: Color = Color::srgb_u8(255, 202, 79);

pub(super) fn toolbar(mut commands: Commands, assets: Res<AssetServer>, mode: Res<ViewMode>) {
    let font = assets.load("kw://v2/art/Lato-Bold.ttf");
    let text = |value: &str, size, color| {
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
    };
    let control = |row: &mut ChildSpawnerCommands,
                   lens: Lens,
                   name: &str,
                   glyph: &str,
                   shortcut: &str,
                   width: Val| {
        if mode.connected && matches!(lens, Lens::Toggle | Lens::Return) {
            return;
        }
        let mut button = row.spawn((
            Button,
            lens,
            Name::new(
                if name.is_empty() {
                    "Close camera"
                } else {
                    name
                }
                .to_owned(),
            ),
            Node {
                border_radius: BorderRadius::all(px(9)),
                height: px(40),
                width,
                column_gap: px(8),
                padding: UiRect::horizontal(px(if name.is_empty() { 0 } else { 13 })),
                justify_content: if shortcut.is_empty() {
                    JustifyContent::Center
                } else {
                    JustifyContent::Start
                },
                align_items: AlignItems::Center,
                ..default()
            },
            BackgroundColor(Color::NONE),
        ));
        match lens {
            Lens::Hero => {
                button.insert(super::host::Order::Move);
            }
            Lens::Operator => {
                button.insert(super::host::Visit);
            }
            Lens::Photo => {
                button.insert(photo::PhotoButton);
            }
            Lens::Energy => {
                button.insert(management::EnergyButton);
            }
            _ => {}
        }
        button.with_children(|b| {
            b.spawn((
                ImageNode::new(assets.load(format!("kw://v2/art/icons/{glyph}.png"))).with_color(
                    if matches!(
                        lens,
                        Lens::Energy | Lens::Hero | Lens::Follow | Lens::Next | Lens::Camera
                    ) {
                        GOLD
                    } else {
                        PAPER
                    },
                ),
                Node {
                    width: px(20),
                    height: px(20),
                    ..default()
                },
                Pickable::IGNORE,
            ));
            if !name.is_empty() {
                b.spawn(text(name, 16., PAPER));
            }
            if !shortcut.is_empty() {
                b.spawn((
                    text(shortcut, 14., Color::srgb_u8(168, 194, 219)),
                    Node {
                        margin: UiRect::left(Val::Auto),
                        ..default()
                    },
                ));
            }
        });
    };
    for section in [Toolbar::Actions, Toolbar::Camera, Toolbar::Return] {
        let expanded = section == Toolbar::Camera;
        let flat = section == Toolbar::Return;
        commands
            .spawn((
                section,
                Interaction::None,
                FocusPolicy::Block,
                Node {
                    border_radius: BorderRadius::all(px(15)),
                    position_type: PositionType::Absolute,
                    right: px(16),
                    bottom: px(if expanded { 84 } else { 16 }),
                    display: Display::None,
                    width: if expanded { px(300) } else { Val::Auto },
                    flex_direction: if expanded {
                        FlexDirection::Column
                    } else {
                        FlexDirection::Row
                    },
                    row_gap: px(7),
                    column_gap: px(6),
                    padding: UiRect::all(px(if expanded { 14 } else { 6 })),
                    border: UiRect::all(px(1)),
                    ..default()
                },
                BackgroundColor(Color::srgba(0.032, 0.065, 0.103, 0.965)),
                BorderColor::all(Color::srgba(0.72, 0.82, 0.93, 0.24)),
                GlobalZIndex(27),
            ))
            .with_children(|panel| {
                if flat {
                    control(panel, Lens::Return, "Back to 3D", "layers", "F6", px(168));
                } else if !expanded {
                    for (lens, label, glyph) in [
                        (Lens::Energy, "Energy", "zap"),
                        (Lens::Hero, "Hero", "shield"),
                        (Lens::Follow, "Follow", "focus"),
                        (Lens::Next, "Next", "next"),
                        (Lens::Stop, "Stop", "close"),
                        (Lens::Camera, "Camera", "camera"),
                        (Lens::Menu, "Menu", "menu"),
                    ] {
                        control(panel, lens, label, glyph, "", Val::Auto);
                    }
                } else {
                    panel
                        .spawn(Node {
                            align_items: AlignItems::Center,
                            justify_content: JustifyContent::SpaceBetween,
                            width: percent(100),
                            margin: UiRect::bottom(px(4)),
                            ..default()
                        })
                        .with_children(|header| {
                            header.spawn(text("Camera", 22., PAPER));
                            control(header, Lens::Close, "", "close", "", px(40));
                        });
                    for (a, b) in [
                        (
                            (Lens::Left, "Orbit left", "left"),
                            (Lens::Right, "Orbit right", "right"),
                        ),
                        (
                            (Lens::Wider, "Zoom out", "minus"),
                            (Lens::Closer, "Zoom in", "plus"),
                        ),
                    ] {
                        panel
                            .spawn(Node {
                                width: percent(100),
                                column_gap: px(6),
                                ..default()
                            })
                            .with_children(|row| {
                                for (lens, label, glyph) in [a, b] {
                                    control(row, lens, label, glyph, "", px(132));
                                }
                            });
                    }
                    for (lens, label, glyph, key) in [
                        (Lens::Fit, "Fit station", "fit", "Home"),
                        (Lens::Row, "Charging row", "plug", "V"),
                        (Lens::Neighborhood, "Neighborhood", "pin", "C"),
                        (Lens::Workshop, "Fleet service", "wrench", "Shift+C"),
                        (Lens::Operator, "Hero view", "eye", "O"),
                        (Lens::Photo, "Photo mode", "camera", "F8"),
                        (Lens::Toggle, "Switch to 2D", "layers", "F6"),
                    ] {
                        control(panel, lens, label, glyph, key, percent(100));
                    }
                    panel.spawn((
                        text(
                            "Drag to pan. Right or middle drag to orbit. Scroll or pinch to zoom.",
                            15.,
                            Color::srgb_u8(181, 199, 219),
                        ),
                        Node {
                            margin: UiRect::axes(px(3), px(5)),
                            ..default()
                        },
                    ));
                }
            });
    }
}

#[allow(clippy::too_many_arguments)]
pub(super) fn lens_controls(
    energy: Res<management::EnergyView>,
    selected: Res<SelectedChargerEntity>,
    build: Res<BuildState>,
    mut mode: ResMut<ViewMode>,
    state: Res<State<AppState>>,
    setup: Option<Res<SetupStep>>,
    mut next: ResMut<NextState<AppState>>,
    modals: Query<(), management::BlockingModal>,
    (scene, sites, profile, orders): (
        Res<Scene>,
        Res<MultiSiteManager>,
        Res<PlayerProfile>,
        Res<super::host::Patrol>,
    ),
    units: Query<(&BelongsToSite, &Charger)>,
    tutorial: Res<TutorialState>,
    orbit: Single<&Orbit>,
    mut bars: Query<(&mut Node, &Toolbar)>,
    mut buttons: Query<
        (Ref<Interaction>, &Lens, &mut BackgroundColor, &mut Node),
        Without<Toolbar>,
    >,
    keyboard: Res<ButtonInput<KeyCode>>,
) {
    let show = scene.site.is_some()
        && *state.get() == AppState::Playing
        && mode.photo.is_none()
        && world_input_enabled(setup, Some(tutorial), modals);
    if show && !mode.connected && keyboard.just_pressed(KeyCode::F6) {
        mode.flat = !mode.flat;
        mode.view_controls = false;
    }
    if !show {
        for (mut bar, _) in &mut bars {
            bar.display = Display::None;
        }
        mode.view_controls = false;
        return;
    }
    let can_visit = !mode.flat
        && !energy.open
        && !mode.follow.enabled
        && !mode.locations
        && build.selected_tool == BuildTool::Select
        && selected.0.is_none();
    let mut row = keyboard.just_pressed(KeyCode::KeyV)
        || (can_visit && std::mem::take(&mut mode.opening_row));
    let mut district = keyboard.just_pressed(KeyCode::KeyC);
    let quarry = sites
        .active_site()
        .is_some_and(|s| s.archetype == SiteArchetype::Dirtworks);
    let mut workshop = quarry && keyboard.any_pressed([KeyCode::ShiftLeft, KeyCode::ShiftRight]);
    for (interaction, button, mut bg, mut node) in &mut buttons {
        node.display = if match button {
            Lens::Hero => can_visit && profile.character.is_some() && !mode.drawer,
            Lens::Follow => !mode.flat && !mode.follow.enabled,
            Lens::Stop | Lens::Next => !mode.flat && mode.follow.enabled,
            Lens::Return => mode.flat,
            Lens::Operator | Lens::Row | Lens::Neighborhood => can_visit,
            Lens::Workshop => can_visit && quarry,
            Lens::Photo => !mode.flat && !energy.open && build.selected_tool == BuildTool::Select,
            _ => !mode.flat,
        } {
            Display::Flex
        } else {
            Display::None
        };
        bg.0 = if (matches!(button, Lens::Camera) && mode.view_controls)
            || (matches!(button, Lens::Hero) && orders.choosing)
        {
            Color::srgb_u8(23, 98, 87)
        } else if matches!(button, Lens::Energy) && energy.open {
            Color::srgb_u8(90, 68, 26)
        } else if *interaction == Interaction::None {
            Color::srgba(1., 1., 1., 0.065)
        } else {
            Color::srgba(1., 1., 1., 0.20)
        };
        if interaction.is_changed() && *interaction == Interaction::Pressed {
            mode.manage = false;
            if !matches!(
                button,
                Lens::Operator | Lens::Row | Lens::Neighborhood | Lens::Workshop
            ) {
                mode.focus = None;
            }
            if matches!(
                button,
                Lens::Closer | Lens::Wider | Lens::Left | Lens::Right
            ) && mode.follow.enabled
            {
                mode.follow.manual = true;
            }
            match button {
                Lens::Energy | Lens::Hero | Lens::Photo | Lens::Operator | Lens::Close => {
                    mode.view_controls = false
                }
                Lens::Menu => {
                    mode.view_controls = false;
                    if mode.connected {
                        mode.local_menu = true;
                    } else {
                        kilowatt_tycoon::states::request_pause(&mut next);
                    }
                }
                Lens::Camera => mode.view_controls = !mode.view_controls,
                Lens::Toggle | Lens::Return => {
                    mode.view_controls = false;
                    mode.flat = !mode.flat;
                }
                Lens::Follow => mode.follow.enabled = true,
                Lens::Stop => mode.follow.enabled = false,
                Lens::Next => mode.follow.next = true,
                Lens::Row => row = true,
                Lens::Neighborhood | Lens::Workshop => {
                    district = true;
                    workshop = *button == Lens::Workshop;
                }
                Lens::Fit => {
                    mode.reset = true;
                    mode.view_controls = false;
                }
                Lens::Closer | Lens::Wider => {
                    mode.nav.frame.zoom = if *button == Lens::Closer { 0.25 } else { -0.25 };
                }
                Lens::Left => mode.nav.frame.turn.x -= 0.34,
                Lens::Right => mode.nav.frame.turn.x += 0.34,
            }
        }
    }
    if (row || district)
        && can_visit
        && let Some(site) = sites.active_site().filter(|s| Some(s.id) == scene.site)
    {
        mode.manage = false;
        let current = mode.focus.as_ref().unwrap_or(&orbit);
        mode.focus = if district {
            Some(super::neighborhood::visit(site, current, workshop))
        } else {
            let busy: Vec<_> = units
                .iter()
                .filter(|(owner, charger)| owner.site_id == site.id && charger.is_charging)
                .filter_map(|(_, charger)| charger.grid_position)
                .collect();
            charging_row(&scene, site, &busy, current)
        };
        mode.view_controls = false;
    }
    for (mut bar, kind) in &mut bars {
        let visible = match kind {
            Toolbar::Actions => !mode.flat,
            Toolbar::Return => mode.flat,
            Toolbar::Camera => !mode.flat && mode.view_controls,
        };
        bar.display = if visible {
            Display::Flex
        } else {
            Display::None
        };
    }
}

/// Frame a short run of bays looking in from its access aisle. Use the same
/// stable order on every keypress, even when a new customer starts charging.
pub(super) fn charging_row(
    scene: &Scene,
    site: &SiteState,
    busy: &[(i32, i32)],
    current: &Orbit,
) -> Option<Orbit> {
    let mut bays: Vec<_> = site
        .grid
        .get_charger_bays()
        .into_iter()
        .map(|(x, y, _)| (x, y))
        .collect();
    if bays.is_empty() {
        bays = site.grid.get_parking_bays();
    }
    bays.sort_unstable_by_key(|&(x, y)| (y, x));
    // Curbside posts face each other across the street. Look in from the
    // driving lane so the trees along the sidewalk don't hide the cabinet.
    let curbside = site.grid.count_content(TileContent::Sidewalk) != 0;
    let mut remaining = bays.as_slice();
    let mut shots = Vec::new();
    let point = |x, y| scene.map(SiteGrid::grid_to_world(x, y) + site.world_offset());
    while let Some(&(x, y)) = remaining.first() {
        let facing = site.grid.get_content(x, y);
        let (dx, dy) = facing.charger_offset()?;
        let count = remaining
            .iter()
            .take_while(|&&(i, j)| j == y && i - x <= 4 && site.grid.get_content(i, j) == facing)
            .count();
        let (group, rest) = remaining.split_at(count);
        remaining = rest;
        let sessions = group
            .iter()
            .filter(|&&(i, j)| busy.contains(&(i + dx, j + dy)))
            .count();
        let start = point(x, y);
        let end = point(group[count - 1].0, y);
        let span = start.distance(end);
        let (height, pitch, angle, distance) = match site.archetype {
            SiteArchetype::ParkingLot if curbside => (1.42, 0.254, -0.63, 12.4),
            SiteArchetype::FleetDepot => (1.68, 0.31, 0.82, (14. + span * 0.80).max(20.)),
            SiteArchetype::Marina => (1.0, 0.30, 0.68, 12.4 + span * 0.8),
            SiteArchetype::ScooterHub => (0.95, 0.26, 0.56, 7.5 + span * 0.84),
            _ => (1.05, 0.28, 0.56, (8. + span * 0.86).max(10.2)),
        };
        shots.push((
            sessions,
            Orbit {
                focus: (start + end) * 0.5
                    + (point(x + dx, y + dy) - start) * 0.31
                    + Vec3::Y * height,
                yaw: if dx < 0 || dy > 0 {
                    -angle
                } else {
                    std::f32::consts::PI - angle
                },
                pitch,
                distance,
                fit: current.fit,
            },
        ));
    }
    if let Some(i) = shots
        .iter()
        .position(|(_, view)| current.focus.distance(view.focus) < 1.)
    {
        return Some(shots[(i + 1) % shots.len()].1);
    }
    shots
        .into_iter()
        .min_by_key(|(sessions, _)| std::cmp::Reverse(*sessions))
        .map(|(_, shot)| shot)
}

#[test]
fn frames_both_curbside_posts_from_the_driving_lane() {
    let mut site = SiteState::new(
        SiteId(1),
        SiteArchetype::ParkingLot,
        String::new(),
        500.,
        1.,
        1,
        (16, 14),
    );
    site.grid.set_tile_content(5, 3, TileContent::Sidewalk);
    site.grid
        .set_tile_content(6, 4, TileContent::ParkingBaySouth);
    site.grid
        .set_tile_content(9, 4, TileContent::ParkingBayNorth);
    let scene = Scene {
        center: site.world_offset() + SiteGrid::grid_to_world(6, 4),
        ..default()
    };
    let left = charging_row(&scene, &site, &[], &Orbit::default()).unwrap();
    let right = charging_row(&scene, &site, &[], &left).unwrap();
    assert!(left.eye().x > left.focus.x);
    assert!(right.eye().x < right.focus.x);
}

#[cfg(test)]
#[test]
fn visits_charging_rows_in_map_order_after_the_busiest() {
    let mut site = SiteState::new(
        SiteId(3),
        SiteArchetype::ParkingLot,
        String::new(),
        500.,
        1.,
        1,
        (16, 16),
    );
    let scene = Scene {
        center: site.world_offset() + SiteGrid::grid_to_world(6, 6),
        ..default()
    };
    let start = Orbit::default();
    assert!(charging_row(&scene, &site, &[], &start).is_none());
    for x in [2, 4, 8, 10, 12] {
        site.grid
            .set_tile_content(x, 5, TileContent::ParkingBaySouth);
        site.grid.set_tile_content(x, 6, TileContent::Lot);
    }
    let preview = charging_row(&scene, &site, &[], &start).unwrap();
    assert_eq!(preview.focus.x, -12.);
    for x in [2, 8, 10, 12] {
        site.grid
            .place_charger(x, 5, ChargerPadType::DCFC150)
            .unwrap();
    }
    let busy = charging_row(&scene, &site, &[(8, 6), (10, 6), (2, 6)], &start).unwrap();
    assert_eq!(busy.focus.x, 16.);
    let next = charging_row(&scene, &site, &[(8, 6)], &busy).unwrap();
    assert_eq!(next.focus.x, -16.);
    assert_eq!(
        charging_row(&scene, &site, &[], &next).unwrap().focus,
        busy.focus
    );
}
