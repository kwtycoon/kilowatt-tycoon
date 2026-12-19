//! Build mode input handling - click to place, drag to place, sell
//!
//! Uses PNG assets for the placement cursor (generated from SVG source files).

use crate::audio::{PlaySfx, SfxKind};
use crate::components::power::Transformer;
use crate::helpers::{GamePointer, WorldProjection, canopy_layout, canopy_scale};
use crate::resources::{
    BuildState, BuildTool, GameState, ImageAssets, MultiSiteManager, SiteGrid, SiteState,
    TileContent,
};
use crate::systems::garage::Kit;
use crate::ui::input::Interaction;
use bevy::prelude::*;
use bevy::sprite::Anchor;

pub(crate) use kwt_company::systems::build_input::transaction;
pub(crate) use transaction::try_place_tile;
pub use transaction::{buy_opening, validate_placement, validate_placement_with_kit};

/// Marker for the placement cursor preview
#[derive(Component)]
pub struct PlacementCursor;

/// Marker for the sell cursor highlight overlay
#[derive(Component)]
pub struct SellCursor;

/// Get the image handle for a build tool
fn get_tool_image(tool: BuildTool, assets: &ImageAssets) -> Option<Handle<Image>> {
    match tool {
        BuildTool::Select | BuildTool::Road | BuildTool::ParkingBay | BuildTool::Sell => None,
        BuildTool::ChargerL2 => Some(assets.charger_l2_available.clone()),
        BuildTool::ChargerDCFC50 => Some(assets.charger_dcfc50_available.clone()),
        BuildTool::ChargerDCFC100 => Some(assets.charger_dcfc100_available.clone()),
        BuildTool::ChargerDCFC150 => Some(assets.charger_dcfc150_available.clone()),
        BuildTool::ChargerDCFC350 => Some(assets.charger_dcfc350_available.clone()),
        BuildTool::ChargerMCS1000 => Some(assets.charger_mcs_available.clone()),
        BuildTool::Transformer100kVA
        | BuildTool::Transformer500kVA
        | BuildTool::Transformer1000kVA
        | BuildTool::Transformer2500kVA => Some(assets.prop_transformer.clone()),
        BuildTool::SolarCanopy => Some(assets.prop_solar_array_ground.clone()),
        BuildTool::PhotovoltaicCanopy => Some(assets.prop_photovoltaic_canopy.clone()),
        BuildTool::BatteryStorage => Some(assets.prop_battery_container.clone()),
        BuildTool::SecuritySystem => Some(assets.prop_security_system.clone()),
        BuildTool::RfBooster => Some(assets.prop_rf_booster.clone()),
        BuildTool::AmenityWifiRestrooms => Some(assets.prop_amenity_wifi_restrooms.clone()),
        BuildTool::AmenityLoungeSnacks => Some(assets.prop_amenity_lounge_snacks.clone()),
        BuildTool::AmenityRestaurant => Some(assets.prop_amenity_restaurant_premium.clone()),
        BuildTool::AmenityDriverRestLounge => Some(assets.prop_amenity_driver_rest_lounge.clone()),
    }
}

/// Get the visual scale for a build tool's preview sprite using actual PNG dimensions
fn get_tool_visual_scale(tool: BuildTool, image: &Image) -> f32 {
    use crate::resources::sprite_metadata;

    let intended_size = if let Some(model) = tool.charger_model() {
        sprite_metadata::charger_world_size(model.to_charger_type(), model.power_kw())
    } else if tool == BuildTool::PhotovoltaicCanopy {
        sprite_metadata::photovoltaic_canopy_world_size()
    } else if tool.equipment().is_some() {
        let (w, h) = tool.footprint_size().dimensions();
        sprite_metadata::prop_world_size(w as f32, h as f32)
    } else {
        return 1.;
    };

    intended_size.scale_for_image(image)
}

fn canopy_preview_placement(
    grid: &SiteGrid,
    x: i32,
    y: i32,
) -> Option<crate::resources::PhotovoltaicCanopyPlacement> {
    grid.preview_photovoltaic_canopy_at(x, y).ok()
}

fn canopy_preview_center(canopy: &crate::resources::PhotovoltaicCanopyPlacement) -> Vec2 {
    canopy_layout(canopy).sprite_bottom_center_world
}

fn canopy_preview_scale(
    canopy: &crate::resources::PhotovoltaicCanopyPlacement,
    image: Option<&Image>,
) -> Vec3 {
    let layout = canopy_layout(canopy);
    canopy_scale(image, &layout)
}

/// Use the same ray for placement, selling and cursor previews. Clicking the top
/// of a cabinet should sell the pad beneath it, not an object behind it.
pub fn build_target(
    camera: &crate::helpers::WorldView,
    cursor: Vec2,
    tool: BuildTool,
    site: &SiteState,
) -> Option<Vec2> {
    let grid = &site.grid;
    let offset = site.world_offset();
    if tool == BuildTool::Sell && camera.site.is_some() {
        let pads = grid
            .iter_tiles()
            .filter(|(_, tile)| tile.charger_type.is_some())
            .map(|((x, y), _)| {
                let center = SiteGrid::grid_to_world(x, y) + offset;
                (center, center)
            });
        if let Some(center) = camera.charger_at(cursor, pads) {
            return Some(center);
        }
    }
    let point = camera.world_at(cursor)?;
    if camera.site.is_some()
        && tool.is_charger()
        && let Some((x, y)) = crate::helpers::parking::pad_at(grid, site.archetype, point - offset)
    {
        return Some(SiteGrid::grid_to_world(x, y) + offset);
    }
    Some(point)
}

/// System to handle mouse clicks for tile placement
pub fn build_placement_system(
    #[cfg(feature = "v2")] mut station_input: crate::ui::StationInput,
    mut build_state: ResMut<BuildState>,
    mut game_state: ResMut<GameState>,
    mut multi_site: ResMut<MultiSiteManager>,
    pointer: Res<GamePointer>,
    camera_query: WorldProjection,
    ui_interactions: Query<&Interaction>,
    transformers: Query<&Transformer>,
    kit: Option<Res<Kit>>,
    units: Query<(
        &crate::components::Charger,
        &crate::components::BelongsToSite,
    )>,
    mut sold_at: Local<Option<Vec2>>,
    mut effects: MessageWriter<PlaySfx>,
) {
    if pointer.just_released && !pointer.just_pressed {
        build_state.is_dragging = false;
        build_state.last_placed_tile = None;
        return;
    }
    // Selection belongs to the inspector, even on a buildable tile.
    // It must never start a placement drag or send a company command.
    if build_state.selected_tool == BuildTool::Select {
        return;
    }
    // Block placement when pointer is over any UI element (buttons, panels, etc.)
    if pointer.just_pressed || pointer.pressed {
        for interaction in &ui_interactions {
            if *interaction != Interaction::None {
                return;
            }
        }
    }

    let Some(site) = multi_site.active_site_mut() else {
        return;
    };
    // A layout edit would renumber the physical directory under the lock.
    if units
        .iter()
        .any(|(c, owner)| owner.site_id == site.id && c.isolated)
    {
        return;
    }
    let world_offset = site.world_offset();
    let kit = kit.as_deref().copied().unwrap_or_default();

    // Building is allowed anytime in Playing state

    // Get camera
    let Some(camera) = camera_query.active() else {
        return;
    };

    let Some(cursor_pos) = pointer.screen_position else {
        return;
    };

    // A removed cabinet exposes the ground behind it. Holding the same click
    // must not also sell that tile. Dragging to another spot still works.
    if camera.site.is_some() && build_state.selected_tool == BuildTool::Sell && pointer.pressed {
        if !pointer.just_pressed && sold_at.is_some_and(|p| p.distance_squared(cursor_pos) < 16.) {
            return;
        }
        *sold_at = Some(cursor_pos);
    }

    // Convert to world coordinates
    let Some(world_pos) = build_target(&camera, cursor_pos, build_state.selected_tool, site) else {
        return;
    };

    // Subtract site world offset before converting to grid coordinates
    let grid_relative_pos = world_pos - world_offset;
    let (grid_x, grid_y) = SiteGrid::world_to_grid(grid_relative_pos);

    // Check if valid grid position
    if !site.grid.is_valid(grid_x, grid_y) {
        return;
    }

    // Handle press
    if pointer.just_pressed {
        build_state.is_dragging = !pointer.just_released;
        build_state.last_placed_tile = None;
    } else if !pointer.pressed
        || !build_state.is_dragging
        || build_state.last_placed_tile == Some((grid_x, grid_y))
    {
        return;
    }

    #[cfg(feature = "v2")]
    if station_input.shared() {
        let tile = (grid_x, grid_y);
        let action = crate::network::Action::Build {
            tool: build_state.selected_tool,
            tile,
            kit,
        };
        if station_input.act(site.id, action).is_ok() {
            build_state.last_placed_tile = Some(tile);
        }
        return;
    }
    try_place_tile(
        &mut build_state,
        &mut game_state,
        site,
        kit,
        &transformers,
        grid_x,
        grid_y,
    );
    if build_state.last_placed_tile == Some((grid_x, grid_y))
        && build_state.selected_tool != BuildTool::Sell
    {
        effects.write(PlaySfx(SfxKind::Place));
    }
}

/// Spawn/update placement cursor preview
pub fn update_placement_cursor(
    mut commands: Commands,
    build_state: Res<BuildState>,
    kit: Option<Res<Kit>>,
    multi_site: Res<MultiSiteManager>,
    game_state: Res<crate::resources::GameState>,
    image_assets: Res<ImageAssets>,
    images: Res<Assets<Image>>,
    pointer: Res<GamePointer>,
    camera_query: WorldProjection,
    mut cursor_query: Query<(Entity, &mut Transform, &mut Sprite), With<PlacementCursor>>,
) {
    // Get active site grid and world offset
    let Some(site) = multi_site.active_site() else {
        return;
    };
    let world_offset = site.world_offset();
    let grid = &site.grid;

    let tool = build_state.selected_tool;

    // Get the tool's image and scale
    let Some(tool_image) = get_tool_image(tool, &image_assets) else {
        // No visual preview for Select, Road, ParkingBay, Sell - despawn cursor
        for (entity, _, _) in &cursor_query {
            commands.entity(entity).try_despawn();
        }
        return;
    };

    // Get camera
    let Some(camera) = camera_query.active() else {
        return;
    };

    let Some(cursor_pos) = pointer.screen_position else {
        // Hide cursor if no pointer position
        for (entity, _, _) in &cursor_query {
            commands.entity(entity).try_despawn();
        }
        return;
    };

    // Convert to world coordinates
    let Some(world_pos) = build_target(&camera, cursor_pos, build_state.selected_tool, site) else {
        return;
    };

    // Subtract site world offset before converting to grid coordinates
    let grid_relative_pos = world_pos - world_offset;
    let (grid_x, grid_y) = SiteGrid::world_to_grid(grid_relative_pos);

    // Validate placement and determine color
    let is_valid = validate_placement_with_kit(
        &tool,
        grid,
        &game_state,
        grid_x,
        grid_y,
        kit.as_deref().copied().unwrap_or_default(),
    );
    let color = if is_valid {
        Color::srgba(0.2, 1.0, 0.2, 0.5) // Semi-transparent green
    } else {
        Color::srgba(1.0, 0.2, 0.2, 0.5) // Semi-transparent red
    };

    // Determine position based on structure size (in grid space)
    let (grid_preview_pos, preview_scale) = if tool == BuildTool::PhotovoltaicCanopy {
        let preview = canopy_preview_placement(grid, grid_x, grid_y);
        let preview_pos = preview
            .as_ref()
            .map(canopy_preview_center)
            .unwrap_or_else(|| SiteGrid::grid_to_world(grid_x, grid_y));
        let preview_scale = if let Some(canopy) = preview.as_ref() {
            canopy_preview_scale(canopy, images.get(&tool_image))
        } else if let Some(image) = images.get(&tool_image) {
            Vec3::splat(get_tool_visual_scale(tool, image))
        } else {
            Vec3::splat(0.25)
        };
        (preview_pos, preview_scale)
    } else if let Some(size) = tool.structure_size() {
        let scale = if let Some(image) = images.get(&tool_image) {
            get_tool_visual_scale(tool, image)
        } else {
            0.125
        };
        (
            SiteGrid::multi_tile_center(grid_x, grid_y, size),
            Vec3::splat(scale),
        )
    } else {
        let scale = if let Some(image) = images.get(&tool_image) {
            get_tool_visual_scale(tool, image)
        } else {
            0.125
        };
        (SiteGrid::grid_to_world(grid_x, grid_y), Vec3::splat(scale))
    };

    // Add world offset to position cursor in world space
    let world_preview_pos = grid_preview_pos + world_offset;
    let (preview_x, preview_y) = (world_preview_pos.x, world_preview_pos.y);

    // Update or spawn cursor
    let desired_anchor = if tool == BuildTool::PhotovoltaicCanopy {
        Anchor::BOTTOM_CENTER
    } else {
        Anchor::CENTER
    };

    if let Some((entity, mut transform, mut sprite)) = cursor_query.iter_mut().next() {
        transform.translation = Vec3::new(preview_x, preview_y, 100.0);
        transform.scale = preview_scale;
        sprite.image = tool_image;
        sprite.color = color;
        commands.entity(entity).insert(desired_anchor);
    } else {
        // Spawn sprite cursor with the actual tool image
        commands.spawn((
            Sprite {
                image: tool_image,
                color,
                ..default()
            },
            Transform::from_xyz(preview_x, preview_y, 100.0).with_scale(preview_scale),
            desired_anchor,
            PlacementCursor,
        ));
    }
}

/// Update/spawn sell cursor highlight overlay when Sell tool is active
pub fn update_sell_cursor(
    mut commands: Commands,
    build_state: Res<BuildState>,
    multi_site: Res<MultiSiteManager>,
    pointer: Res<GamePointer>,
    camera_query: WorldProjection,
    mut cursor_query: Query<(Entity, &mut Transform, &mut Sprite), With<SellCursor>>,
) {
    // Get active site grid and world offset
    let Some(site) = multi_site.active_site() else {
        return;
    };
    let world_offset = site.world_offset();
    let grid = &site.grid;

    let tool = build_state.selected_tool;

    // Only show sell cursor when Sell tool is active
    if tool != BuildTool::Sell {
        // Despawn cursor if it exists
        for (entity, _, _) in &cursor_query {
            commands.entity(entity).try_despawn();
        }
        return;
    }

    // Get camera
    let Some(camera) = camera_query.active() else {
        return;
    };

    let Some(cursor_pos) = pointer.screen_position else {
        // Hide cursor if no pointer position
        for (entity, _, _) in &cursor_query {
            commands.entity(entity).try_despawn();
        }
        return;
    };

    // Convert to world coordinates
    let Some(world_pos) = build_target(&camera, cursor_pos, build_state.selected_tool, site) else {
        return;
    };

    // Subtract site world offset before converting to grid coordinates
    let grid_relative_pos = world_pos - world_offset;
    let (grid_x, grid_y) = SiteGrid::world_to_grid(grid_relative_pos);

    // Check if valid grid position
    if !grid.is_valid(grid_x, grid_y) {
        // Hide cursor if out of bounds
        for (entity, _, _) in &cursor_query {
            commands.entity(entity).try_despawn();
        }
        return;
    }

    let content = grid.get_content(grid_x, grid_y);

    // Determine what we're hovering over and if it can be sold
    let (can_sell, size, grid_highlight_pos) = determine_sell_target(grid, grid_x, grid_y, content);

    // If there's nothing to sell (grass, empty), hide cursor
    if can_sell.is_none() {
        for (entity, _, _) in &cursor_query {
            commands.entity(entity).try_despawn();
        }
        return;
    }

    // Determine color based on sellability
    let color = match can_sell {
        Some(true) => Color::srgba(1.0, 0.8, 0.0, 0.6), // Yellow/orange for sellable
        Some(false) => Color::srgba(1.0, 0.2, 0.2, 0.6), // Red for protected/unsellable
        None => {
            // Hide cursor
            for (entity, _, _) in &cursor_query {
                commands.entity(entity).try_despawn();
            }
            return;
        }
    };

    // Apply world offset to highlight position
    let world_highlight_pos = (
        grid_highlight_pos.0 + world_offset.x,
        grid_highlight_pos.1 + world_offset.y,
    );

    // Calculate size for the highlight rectangle
    let tile_size = crate::resources::TILE_SIZE;
    let (width, height) = match size {
        (1, 1) => (tile_size, tile_size),
        (w, h) => (tile_size * w as f32, tile_size * h as f32),
    };

    // Update or spawn cursor
    if let Some((_, mut transform, mut sprite)) = cursor_query.iter_mut().next() {
        transform.translation = Vec3::new(world_highlight_pos.0, world_highlight_pos.1, 99.0);
        sprite.color = color;
        sprite.custom_size = Some(Vec2::new(width, height));
    } else {
        // Spawn rectangle highlight
        commands.spawn((
            Sprite {
                color,
                custom_size: Some(Vec2::new(width, height)),
                ..default()
            },
            Transform::from_xyz(world_highlight_pos.0, world_highlight_pos.1, 99.0),
            SellCursor,
        ));
    }
}

/// Determine what's being targeted for selling and if it can be sold
/// Returns (Some(can_sell), size, position) or (None, _, _) if nothing to highlight
pub fn determine_sell_target(
    grid: &SiteGrid,
    x: i32,
    y: i32,
    content: TileContent,
) -> (Option<bool>, (i32, i32), (f32, f32)) {
    if let Some(item) = grid.sale_target(x, y) {
        let (ax, ay) = item.anchor;
        let (w, h) = item.dimensions;
        let mut center = SiteGrid::footprint_center(ax, ay, w, h);
        if matches!(item.equipment, crate::resources::Equipment::Charger(_))
            && grid.get_content(ax, ay).is_parking()
        {
            // Legacy layouts placed hardware on the upper edge of the bay.
            center.y += crate::resources::TILE_SIZE / 2. - 8.;
        }
        return (Some(true), (w, h), (center.x, center.y));
    }
    if matches!(
        content,
        TileContent::Grass | TileContent::Empty | TileContent::ChargerPad | TileContent::Lot
    ) {
        return (None, (1, 1), (0., 0.));
    }
    let world = SiteGrid::grid_to_world(x, y);
    (Some(false), (1, 1), (world.x, world.y))
}

/// Keyboard shortcuts for build mode
pub fn build_keyboard_shortcuts(
    mut build_state: ResMut<BuildState>,
    mut keyboard: ResMut<ButtonInput<KeyCode>>,
) {
    // The active tool owns this press in either camera. Leave an idle
    // Escape for the pause menu and clear the entire drag on cancellation.
    if keyboard.just_pressed(KeyCode::Escape) {
        if build_state.selected_tool != BuildTool::Select || build_state.is_dragging {
            build_state.cancel_placement();
            keyboard.clear_just_pressed(KeyCode::Escape);
        }
        return;
    }
    // Number keys for tool selection
    // 1 = L2, 2 = DCFC 50kW, 3 = DCFC 150kW, 4 = DCFC 350kW
    // 5 = Xfmr 500kVA, 6 = Xfmr 1000kVA, 7 = Xfmr 2500kVA
    // 8 = Ground Solar, 9 = PV Canopy, 0 = Battery, - = Sell
    if keyboard.just_pressed(KeyCode::Digit1) {
        build_state.selected_tool = BuildTool::ChargerL2;
    }
    if keyboard.just_pressed(KeyCode::Digit2) {
        build_state.selected_tool = BuildTool::ChargerDCFC50;
    }
    if keyboard.just_pressed(KeyCode::Digit3) {
        build_state.selected_tool = BuildTool::ChargerDCFC150;
    }
    if keyboard.just_pressed(KeyCode::Digit4) {
        build_state.selected_tool = BuildTool::ChargerDCFC350;
    }
    if keyboard.just_pressed(KeyCode::Digit5) {
        build_state.selected_tool = BuildTool::Transformer500kVA;
    }
    if keyboard.just_pressed(KeyCode::Digit6) {
        build_state.selected_tool = BuildTool::Transformer1000kVA;
    }
    if keyboard.just_pressed(KeyCode::Digit7) {
        build_state.selected_tool = BuildTool::Transformer2500kVA;
    }
    if keyboard.just_pressed(KeyCode::Digit8) {
        build_state.selected_tool = BuildTool::SolarCanopy;
    }
    if keyboard.just_pressed(KeyCode::Digit9) {
        build_state.selected_tool = BuildTool::PhotovoltaicCanopy;
    }
    if keyboard.just_pressed(KeyCode::Digit0) {
        build_state.selected_tool = BuildTool::BatteryStorage;
    }
    if keyboard.just_pressed(KeyCode::Minus) {
        build_state.selected_tool = BuildTool::Sell;
    }
    if keyboard.just_pressed(KeyCode::KeyX) || keyboard.just_pressed(KeyCode::Backspace) {
        build_state.selected_tool = BuildTool::Sell;
    }
}

#[cfg(test)]
mod economy_tests;

#[cfg(test)]
mod tests {
    use super::*;
    use crate::data::tiled_loader::{build_site_grid_from_map, extract_template_from_map};
    use crate::resources::{SiteArchetype, SiteId, create_northstar_grid};
    use bevy::ecs::system::SystemState;
    use bevy_ecs_tiled::tiled;

    #[test]
    fn installed_price_and_cash_gate_match_the_actual_number_of_leads() {
        use crate::systems::northstar_movement::queue_test::load_site;
        let kit = Kit {
            wiring: Default::default(),
            finish: 2,
            swivel: true,
        };
        assert_eq!(
            kit.price(BuildTool::BatteryStorage),
            BuildTool::BatteryStorage.cost()
        );
        for (tool, extra) in [
            (BuildTool::ChargerL2, 85),
            (BuildTool::ChargerDCFC50, 170),
            (BuildTool::ChargerDCFC100, 85),
            (BuildTool::ChargerDCFC150, 170),
            (BuildTool::ChargerDCFC350, 170),
            (BuildTool::ChargerMCS1000, 85),
        ] {
            let mut world = World::new();
            let mut state = SystemState::<Query<&Transformer>>::new(&mut world);
            let transformers = state.get(&world).unwrap();
            let mut site = load_site(SiteArchetype::ParkingLot);
            let (x, y) = site
                .grid
                .get_parking_bays()
                .into_iter()
                .find_map(|(x, y)| {
                    let (dx, dy) = site.grid.get_content(x, y).charger_offset()?;
                    let pad = (x + dx, y + dy);
                    site.grid.charger_bay_for_pad(pad.0, pad.1).map(|_| pad)
                })
                .unwrap();
            let mut build = BuildState {
                selected_tool: tool,
                ..default()
            };
            let mut game = GameState::default();
            let price = tool.cost() + extra;
            assert_eq!(kit.price(tool), price);
            assert_eq!(Kit::default().price(tool), tool.cost());
            assert!(game.try_spend_build(game.cash as i32 - price + 1));
            assert!(validate_placement(&tool, &site.grid, &game, x, y));
            assert!(!validate_placement_with_kit(
                &tool, &site.grid, &game, x, y, kit
            ));
            let revision = site.grid.revision;
            try_place_tile(&mut build, &mut game, &mut site, kit, &transformers, x, y);
            assert_eq!(site.grid.revision, revision);
            assert!(site.pending_charger_kits.is_empty());
            assert_eq!(game.cash, (price - 1) as f32);
            game.add_charging_revenue(1.);
            assert!(validate_placement_with_kit(
                &tool, &site.grid, &game, x, y, kit
            ));
            let entries = game.ledger.transaction_count();
            for _ in 0..2 {
                try_place_tile(&mut build, &mut game, &mut site, kit, &transformers, x, y);
            }
            assert_eq!(game.cash, 0.);
            assert_eq!(game.ledger.transaction_count(), entries + 1);
            assert_eq!(site.pending_charger_kits.len(), 1);
            let purchase = site.pending_charger_kits[0];
            let mut unit = crate::components::Charger {
                charger_type: purchase.model.to_charger_type(),
                leads: Some(purchase.model.lead_set()),
                rated_power_kw: purchase.model.power_kw(),
                ..default()
            };
            purchase.kit.install(&mut unit);
            assert_eq!(unit.connectors.finish, 2);
            assert_eq!(
                unit.connectors.reinforced_guide,
                [true, unit.lead_count() == 2]
            );
            assert_eq!(unit.lead_count() as i32 * 85, extra);
        }
    }

    #[test]
    fn charger_sales_keep_all_authored_islands_intact_and_out_of_traffic() {
        let mut world = World::new();
        let mut state = SystemState::<Query<&Transformer>>::new(&mut world);
        let transformers = state.get(&world).unwrap();
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("assets/maps");
        for (file, count) in [
            ("01_first_street.tmx", 8),
            ("02_quick_charge_express.tmx", 2),
            ("03_central_fleet_plaza.tmx", 24),
            ("04_scooter_alley.tmx", 36),
            ("05_breakwater_marina.tmx", 12),
            ("06_dirtworks_depot.tmx", 6),
            ("07_frostpeak_resort.tmx", 10),
            ("08_canal_street.tmx", 4),
        ] {
            let map = tiled::Loader::new().load_tmx_map(root.join(file)).unwrap();
            let layout = extract_template_from_map(&map)
                .unwrap()
                .initial_layout
                .unwrap();
            let grid =
                build_site_grid_from_map(&map, layout.entry_pos.unwrap(), layout.exit_pos.unwrap());
            let bays = grid.get_parking_bays();
            let mut site = SiteState::new(
                SiteId(1),
                SiteArchetype::ParkingLot,
                file.to_owned(),
                500.,
                1.,
                1,
                (grid.width, grid.height),
            );
            site.grid = grid;
            assert_eq!(bays.len(), count, "{file}");
            for &(x, y) in &bays {
                let (dx, dy) = site.grid.get_content(x, y).charger_offset().unwrap();
                let pad = (x + dx, y + dy);
                let center = SiteGrid::grid_to_world(pad.0, pad.1);
                let mut game = GameState::default();
                let mut build = BuildState::default();
                let tool = BuildTool::ChargerDCFC100;
                for target in [(x, y), pad] {
                    let cash = game.cash;
                    assert!(validate_placement(&tool, &site.grid, &game, pad.0, pad.1));
                    build.selected_tool = tool;
                    try_place_tile(
                        &mut build,
                        &mut game,
                        &mut site,
                        Kit::default(),
                        &transformers,
                        pad.0,
                        pad.1,
                    );
                    assert!(site.pending_video_ad_chargers.contains(&pad));
                    assert!(!validate_placement(&tool, &site.grid, &game, pad.0, pad.1));
                    let content = site.grid.get_content(target.0, target.1);
                    assert_eq!(
                        determine_sell_target(&site.grid, target.0, target.1, content),
                        (Some(true), (1, 1), (center.x, center.y))
                    );
                    build.selected_tool = BuildTool::Sell;
                    try_place_tile(
                        &mut build,
                        &mut game,
                        &mut site,
                        Kit::default(),
                        &transformers,
                        target.0,
                        target.1,
                    );
                    assert_eq!(game.cash, cash - (tool.cost() / 2) as f32);
                    assert!(site.pending_video_ad_chargers.is_empty());
                    assert!(site.pending_charger_kits.is_empty());
                    assert_eq!(site.grid.get_content(pad.0, pad.1), TileContent::ChargerPad);
                    assert_eq!(
                        determine_sell_target(&site.grid, pad.0, pad.1, TileContent::ChargerPad).0,
                        None
                    );
                    assert!(validate_placement(&tool, &site.grid, &game, pad.0, pad.1));
                    assert!(!validate_placement(
                        &BuildTool::RfBooster,
                        &site.grid,
                        &game,
                        pad.0,
                        pad.1
                    ));
                }
            }
            assert!(site.grid.get_charger_bays().is_empty());
            let routes = create_northstar_grid(&site.grid);
            for (x, y) in bays {
                let (dx, dy) = site.grid.get_content(x, y).charger_offset().unwrap();
                assert!(routes.is_passable(UVec3::new(x as u32, y as u32, 0)));
                assert!(!routes.is_passable(UVec3::new((x + dx) as u32, (y + dy) as u32, 0)));
            }
        }
    }
}
