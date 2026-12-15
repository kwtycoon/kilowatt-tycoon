//! Build mode input handling - click to place, drag to place, sell
//!
//! Uses PNG assets for the placement cursor (generated from SVG source files).

use crate::audio::{PlaySfx, SfxKind};
use crate::components::power::Transformer;
use crate::helpers::{GamePointer, WorldProjection, canopy_layout, canopy_scale};
use crate::resources::{
    AmenityType, BuildState, BuildTool, ChargerPadType, GameState, ImageAssets, MultiSiteManager,
    SellResult, SiteGrid, SiteState, TileContent,
};
use crate::systems::garage::{Kit, Purchase};
use bevy::prelude::*;
use bevy::sprite::Anchor;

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
    use crate::components::charger::ChargerType;
    use crate::resources::sprite_metadata;

    let intended_size = match tool {
        BuildTool::Select | BuildTool::Road | BuildTool::ParkingBay | BuildTool::Sell => {
            // These don't have visual previews
            return 1.0;
        }
        // Chargers: use sprite metadata for intended world size
        BuildTool::ChargerL2 => sprite_metadata::charger_world_size(ChargerType::AcLevel2, 11.5),
        BuildTool::ChargerDCFC50 => sprite_metadata::charger_world_size(ChargerType::DcFast, 50.0),
        BuildTool::ChargerDCFC100 => {
            sprite_metadata::charger_world_size(ChargerType::DcFast, 100.0)
        }
        BuildTool::ChargerDCFC150 => {
            sprite_metadata::charger_world_size(ChargerType::DcFast, 150.0)
        }
        BuildTool::ChargerDCFC350 => {
            sprite_metadata::charger_world_size(ChargerType::DcFast, 350.0)
        }
        // Props: use tile-based sizing
        BuildTool::Transformer100kVA
        | BuildTool::Transformer500kVA
        | BuildTool::Transformer1000kVA
        | BuildTool::Transformer2500kVA => sprite_metadata::prop_world_size(2.0, 2.0),
        BuildTool::SolarCanopy => sprite_metadata::prop_world_size(3.0, 2.0),
        BuildTool::PhotovoltaicCanopy => sprite_metadata::photovoltaic_canopy_world_size(),
        BuildTool::BatteryStorage => sprite_metadata::prop_world_size(2.0, 2.0),
        BuildTool::SecuritySystem => sprite_metadata::prop_world_size(2.0, 2.0),
        BuildTool::RfBooster => sprite_metadata::prop_world_size(1.0, 1.0),
        BuildTool::AmenityWifiRestrooms => sprite_metadata::prop_world_size(3.0, 3.0),
        BuildTool::AmenityLoungeSnacks => sprite_metadata::prop_world_size(4.0, 4.0),
        BuildTool::AmenityRestaurant => sprite_metadata::prop_world_size(5.0, 4.0),
        BuildTool::AmenityDriverRestLounge => sprite_metadata::prop_world_size(3.0, 3.0),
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

fn canopy_placement_cost(grid: &SiteGrid, x: i32, y: i32) -> Option<i32> {
    canopy_preview_placement(grid, x, y)
        .map(|preview| BuildTool::canopy_cost_for_span(preview.span_chargers))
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
    mut build_state: ResMut<BuildState>,
    mut game_state: ResMut<GameState>,
    mut multi_site: ResMut<MultiSiteManager>,
    pointer: Res<GamePointer>,
    camera_query: WorldProjection,
    ui_interactions: Query<&Interaction>,
    transformers: Query<&Transformer>,
    kit: Option<Res<Kit>>,
    mut sold_at: Local<Option<Vec2>>,
    mut effects: MessageWriter<PlaySfx>,
) {
    if pointer.just_released && !pointer.just_pressed {
        build_state.is_dragging = false;
        build_state.last_placed_tile = None;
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

/// Try to place the currently selected tool at the given grid position
pub(crate) fn try_place_tile(
    build_state: &mut BuildState,
    game_state: &mut GameState,
    site: &mut SiteState,
    kit: Kit,
    transformers: &Query<&Transformer>,
    x: i32,
    y: i32,
) {
    let tool = build_state.selected_tool;
    let grid = &mut site.grid;
    let pending_video_ad_chargers = &mut site.pending_video_ad_chargers;
    let site_id = site.id;

    match tool {
        BuildTool::Select | BuildTool::Road | BuildTool::ParkingBay => {
            // Select mode or deprecated tools - don't place anything
        }
        BuildTool::ChargerL2
        | BuildTool::ChargerDCFC50
        | BuildTool::ChargerDCFC100
        | BuildTool::ChargerDCFC150
        | BuildTool::ChargerDCFC350 => {
            if let Some((bay_x, bay_y)) = grid.charger_bay_for_pad(x, y) {
                let charger_type = match tool {
                    BuildTool::ChargerL2 => ChargerPadType::L2,
                    BuildTool::ChargerDCFC50 => ChargerPadType::DCFC50,
                    BuildTool::ChargerDCFC100 => ChargerPadType::DCFC100,
                    BuildTool::ChargerDCFC150 => ChargerPadType::DCFC150,
                    BuildTool::ChargerDCFC350 => ChargerPadType::DCFC350,
                    _ => unreachable!(),
                };

                let price = kit.price(tool);
                if game_state.can_afford_build(price)
                    && grid.place_charger(bay_x, bay_y, charger_type).is_ok()
                {
                    game_state.try_spend_build(price);
                    site.pending_charger_kits.push(Purchase {
                        pad: (x, y),
                        model: charger_type,
                        kit,
                    });
                    build_state.last_placed_tile = Some((x, y));

                    // DC 100kW has built-in video ads - auto-enable
                    if charger_type.has_built_in_video_ads() {
                        pending_video_ad_chargers.insert((x, y));
                        info!(
                            "Placed {:?} charger with built-in video ads at pad ({}, {}) for bay ({}, {})",
                            charger_type, x, y, bay_x, bay_y
                        );
                    } else {
                        info!(
                            "Placed {:?} charger at pad ({}, {}) for bay ({}, {})",
                            charger_type, x, y, bay_x, bay_y
                        );
                    }
                }
            }
        }
        BuildTool::Transformer100kVA
        | BuildTool::Transformer500kVA
        | BuildTool::Transformer1000kVA
        | BuildTool::Transformer2500kVA => {
            let kva = tool.transformer_kva().unwrap_or(500.0);
            if game_state.can_afford_build(tool.cost()) && grid.place_transformer(x, y, kva).is_ok()
            {
                game_state.try_spend_build(tool.cost());
                build_state.last_placed_tile = Some((x, y));
                info!("Placed {} kVA transformer at ({}, {})", kva as i32, x, y);
            }
        }
        BuildTool::SolarCanopy => {
            if game_state.can_afford_build(tool.cost()) && grid.place_solar(x, y).is_ok() {
                game_state.try_spend_build(tool.cost());
                build_state.last_placed_tile = Some((x, y));
                info!("Placed solar array at ({}, {})", x, y);
            }
        }
        BuildTool::PhotovoltaicCanopy => {
            if let Ok(preview) = grid.preview_photovoltaic_canopy_at(x, y) {
                let cost = BuildTool::canopy_cost_for_span(preview.span_chargers);
                if game_state.can_afford_build(cost) && grid.place_photovoltaic_canopy(x, y).is_ok()
                {
                    game_state.try_spend_build(cost);
                    build_state.last_placed_tile = Some(preview.anchor_bay_pos);
                    info!(
                        "Placed photovoltaic canopy covering {} chargers at bay ({}, {})",
                        preview.span_chargers, preview.anchor_bay_pos.0, preview.anchor_bay_pos.1
                    );
                }
            }
        }
        BuildTool::BatteryStorage => {
            if game_state.can_afford_build(tool.cost()) && grid.place_battery(x, y).is_ok() {
                game_state.try_spend_build(tool.cost());
                build_state.last_placed_tile = Some((x, y));
                info!("Placed battery storage (2x2) at ({}, {})", x, y);
            }
        }
        BuildTool::SecuritySystem => {
            if game_state.can_afford_build(tool.cost()) && grid.place_security_system(x, y).is_ok()
            {
                game_state.try_spend_build(tool.cost());
                build_state.last_placed_tile = Some((x, y));
                info!("Placed security system (2x2) at ({}, {})", x, y);
            }
        }
        BuildTool::RfBooster => {
            if game_state.can_afford_build(tool.cost())
                && grid.get_content(x, y) == TileContent::Lot
            {
                grid.set_tile_content(x, y, TileContent::BoosterPad);
                game_state.try_spend_build(tool.cost());
                build_state.last_placed_tile = Some((x, y));
                info!("Placed RF booster at ({}, {})", x, y);
            }
        }
        BuildTool::AmenityWifiRestrooms => {
            if game_state.can_afford_build(tool.cost())
                && grid.place_amenity(x, y, AmenityType::WifiRestrooms).is_ok()
            {
                game_state.try_spend_build(tool.cost());
                build_state.last_placed_tile = Some((x, y));
                info!("Placed WiFi+Restrooms (3x3) at ({}, {})", x, y);
            }
        }
        BuildTool::AmenityLoungeSnacks => {
            if game_state.can_afford_build(tool.cost())
                && grid.place_amenity(x, y, AmenityType::LoungeSnacks).is_ok()
            {
                game_state.try_spend_build(tool.cost());
                build_state.last_placed_tile = Some((x, y));
                info!("Placed Lounge+Snacks (4x4) at ({}, {})", x, y);
            }
        }
        BuildTool::AmenityRestaurant => {
            if game_state.can_afford_build(tool.cost())
                && grid.place_amenity(x, y, AmenityType::Restaurant).is_ok()
            {
                game_state.try_spend_build(tool.cost());
                build_state.last_placed_tile = Some((x, y));
                info!("Placed Restaurant (5x4) at ({}, {})", x, y);
            }
        }
        BuildTool::AmenityDriverRestLounge => {
            if game_state.can_afford_build(tool.cost())
                && grid
                    .place_amenity(x, y, AmenityType::DriverRestLounge)
                    .is_ok()
            {
                game_state.try_spend_build(tool.cost());
                build_state.last_placed_tile = Some((x, y));
                info!("Placed Driver Rest Lounge (3x3) at ({}, {})", x, y);
            }
        }
        BuildTool::Sell => {
            // Burned transformers are forced demolition: $0 resale.
            let destroyed_transformer_target = {
                let content = grid.get_content(x, y);
                if matches!(
                    content,
                    TileContent::TransformerPad | TileContent::TransformerOccupied
                ) {
                    let anchor = if content == TileContent::TransformerPad {
                        Some((x, y))
                    } else {
                        grid.get_tile(x, y).and_then(|t| t.anchor_pos)
                    };
                    if let Some((ax, ay)) = anchor {
                        transformers
                            .iter()
                            .any(|t| t.site_id == site_id && t.grid_pos == (ax, ay) && t.destroyed)
                    } else {
                        false
                    }
                } else {
                    false
                }
            };

            let charger_pad = grid.charger_for_sale(x, y).map(|(pos, _)| pos);
            if let Ok(sold) = grid.sell(x, y) {
                // Refund based on what was sold
                let refund = match sold {
                    SellResult::SoldPhotovoltaicCanopy(span) => {
                        BuildTool::canopy_cost_for_span(span)
                    }
                    SellResult::SoldCharger(charger_type) => {
                        // Selling before the entity sync cancels any ad roll
                        // reserved for this cabinet, including via its bay.
                        if let Some(pos) = charger_pad {
                            pending_video_ad_chargers.remove(&pos);
                            site.pending_charger_kits
                                .retain(|purchase| purchase.pad != pos);
                        }
                        // Refund charger costs (50% via refund function)
                        match charger_type {
                            ChargerPadType::L2 => 3000,
                            ChargerPadType::DCFC50 => 40000,
                            ChargerPadType::DCFC100 => 60000,
                            ChargerPadType::DCFC150 => 80000,
                            ChargerPadType::DCFC350 => 150000,
                        }
                    }
                    SellResult::SoldEquipment(content) => match content {
                        TileContent::TransformerPad => {
                            if destroyed_transformer_target {
                                0
                            } else {
                                50000
                            }
                        } // 2x2 transformer
                        TileContent::SolarPad => 24000,   // 3x2 solar
                        TileContent::BatteryPad => 50000, // 2x2 battery
                        TileContent::SecurityPad => 80000, // 2x2 security system
                        TileContent::BoosterPad => 25000, // 1x1 RF booster
                        TileContent::AmenityWifiRestrooms => 15000, // 3x3
                        TileContent::AmenityLoungeSnacks => 50000, // 4x4
                        TileContent::AmenityRestaurant => 150000, // 5x4
                        TileContent::AmenityDriverRestLounge => 25000, // 3x3
                        _ => 0,
                    },
                };
                if refund > 0 {
                    game_state.refund_build(refund); // refund function gives 50% of the passed cost
                    let actual_refund = refund / 2;
                    info!("Sold at ({}, {}), refunded ${}", x, y, actual_refund);
                }
                build_state.last_placed_tile = Some((x, y));
            }
        }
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

/// Validate if a tool can be placed at the given position
pub fn validate_placement(
    tool: &BuildTool,
    grid: &SiteGrid,
    game_state: &crate::resources::GameState,
    x: i32,
    y: i32,
) -> bool {
    validate_placement_with_kit(tool, grid, game_state, x, y, Kit::default())
}

/// The custom build preview and the purchase use the same installed price.
pub fn validate_placement_with_kit(
    tool: &BuildTool,
    grid: &SiteGrid,
    game_state: &GameState,
    x: i32,
    y: i32,
    kit: Kit,
) -> bool {
    // Check valid grid coordinates
    if !grid.is_valid(x, y) {
        return false;
    }

    let placement_cost = match tool {
        BuildTool::PhotovoltaicCanopy => canopy_placement_cost(grid, x, y).unwrap_or(tool.cost()),
        _ => kit.price(*tool),
    };

    // Check if we can afford it
    if !game_state.can_afford_build(placement_cost) {
        return false;
    }

    match tool {
        BuildTool::Select | BuildTool::Road | BuildTool::ParkingBay | BuildTool::Sell => false,
        BuildTool::ChargerL2
        | BuildTool::ChargerDCFC50
        | BuildTool::ChargerDCFC100
        | BuildTool::ChargerDCFC150
        | BuildTool::ChargerDCFC350 => grid.charger_bay_for_pad(x, y).is_some(),
        BuildTool::Transformer100kVA
        | BuildTool::Transformer500kVA
        | BuildTool::Transformer1000kVA
        | BuildTool::Transformer2500kVA => {
            // Multiple transformers allowed - just check footprint
            grid.can_place_footprint(x, y, crate::resources::StructureSize::TwoByTwo)
                .is_ok()
        }
        BuildTool::SolarCanopy => grid
            .can_place_footprint(x, y, crate::resources::StructureSize::ThreeByTwo)
            .is_ok(),
        BuildTool::PhotovoltaicCanopy => canopy_preview_placement(grid, x, y).is_some(),
        BuildTool::BatteryStorage => grid
            .can_place_footprint(x, y, crate::resources::StructureSize::TwoByTwo)
            .is_ok(),
        BuildTool::SecuritySystem => grid
            .can_place_footprint(x, y, crate::resources::StructureSize::TwoByTwo)
            .is_ok(),
        BuildTool::RfBooster => grid.get_content(x, y) == TileContent::Lot,
        BuildTool::AmenityWifiRestrooms => grid
            .can_place_footprint(x, y, crate::resources::StructureSize::ThreeByThree)
            .is_ok(),
        BuildTool::AmenityLoungeSnacks => grid
            .can_place_footprint(x, y, crate::resources::StructureSize::FourByFour)
            .is_ok(),
        BuildTool::AmenityRestaurant => grid
            .can_place_footprint(x, y, crate::resources::StructureSize::FiveByFour)
            .is_ok(),
        BuildTool::AmenityDriverRestLounge => grid
            .can_place_footprint(x, y, crate::resources::StructureSize::ThreeByThree)
            .is_ok(),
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
    use crate::resources::StructureSize;

    if let Some(canopy) = grid.canopy_covering_tile(x, y) {
        let (anchor_x, anchor_y) = canopy.footprint_anchor();
        let (width, height) = canopy.footprint_dimensions();
        let center = SiteGrid::footprint_center(anchor_x, anchor_y, width, height);
        return (Some(true), (width, height), (center.x, center.y));
    }

    if let Some(((pad_x, pad_y), _)) = grid.charger_for_sale(x, y) {
        let mut center = SiteGrid::grid_to_world(pad_x, pad_y);
        if grid.get_content(pad_x, pad_y).is_parking() {
            // Legacy layouts rendered the unit on the upper edge of the bay.
            center.y += crate::resources::TILE_SIZE / 2.0 - 8.0;
        }
        return (Some(true), (1, 1), (center.x, center.y));
    }

    // Check various content types
    match content {
        TileContent::Grass | TileContent::Empty => {
            // Nothing to sell
            (None, (1, 1), (0.0, 0.0))
        }
        TileContent::Fairway | TileContent::OpenWater | TileContent::Dock | TileContent::CamperBay | TileContent::BoatSlip | TileContent::Road | TileContent::ParkingBayNorth | TileContent::ParkingBaySouth => {
            // Protected - cannot sell
            let world_pos = SiteGrid::grid_to_world(x, y);
            (Some(false), (1, 1), (world_pos.x, world_pos.y))
        }
        TileContent::Entry | TileContent::Exit => {
            // Protected - cannot sell
            let world_pos = SiteGrid::grid_to_world(x, y);
            (Some(false), (1, 1), (world_pos.x, world_pos.y))
        }
        TileContent::TransformerPad => {
            // Find anchor and highlight 2x2
            let (anchor_x, anchor_y) = find_anchor(grid, x, y, content);
            let center = SiteGrid::multi_tile_center(anchor_x, anchor_y, StructureSize::TwoByTwo);
            (Some(true), (2, 2), (center.x, center.y))
        }
        TileContent::SolarPad => {
            // Find anchor and highlight 3x2
            let (anchor_x, anchor_y) = find_anchor(grid, x, y, content);
            let center = SiteGrid::multi_tile_center(anchor_x, anchor_y, StructureSize::ThreeByTwo);
            (Some(true), (3, 2), (center.x, center.y))
        }
        TileContent::BatteryPad => {
            // Find anchor and highlight 2x2
            let (anchor_x, anchor_y) = find_anchor(grid, x, y, content);
            let center = SiteGrid::multi_tile_center(anchor_x, anchor_y, StructureSize::TwoByTwo);
            (Some(true), (2, 2), (center.x, center.y))
        }
        TileContent::SecurityPad => {
            // Find anchor and highlight 2x2
            let (anchor_x, anchor_y) = find_anchor(grid, x, y, content);
            let center = SiteGrid::multi_tile_center(anchor_x, anchor_y, StructureSize::TwoByTwo);
            (Some(true), (2, 2), (center.x, center.y))
        }
        TileContent::AmenityWifiRestrooms => {
            // Find anchor and highlight 3x3
            let (anchor_x, anchor_y) = find_anchor(grid, x, y, content);
            let center =
                SiteGrid::multi_tile_center(anchor_x, anchor_y, StructureSize::ThreeByThree);
            (Some(true), (3, 3), (center.x, center.y))
        }
        TileContent::AmenityLoungeSnacks => {
            // Find anchor and highlight 4x4
            let (anchor_x, anchor_y) = find_anchor(grid, x, y, content);
            let center = SiteGrid::multi_tile_center(anchor_x, anchor_y, StructureSize::FourByFour);
            (Some(true), (4, 4), (center.x, center.y))
        }
        TileContent::AmenityRestaurant => {
            // Find anchor and highlight 5x4
            let (anchor_x, anchor_y) = find_anchor(grid, x, y, content);
            let center = SiteGrid::multi_tile_center(anchor_x, anchor_y, StructureSize::FiveByFour);
            (Some(true), (5, 4), (center.x, center.y))
        }
        TileContent::AmenityDriverRestLounge => {
            let (anchor_x, anchor_y) = find_anchor(grid, x, y, content);
            let center =
                SiteGrid::multi_tile_center(anchor_x, anchor_y, StructureSize::ThreeByThree);
            (Some(true), (3, 3), (center.x, center.y))
        }
        TileContent::TransformerOccupied
        | TileContent::SolarOccupied
        | TileContent::BatteryOccupied
        | TileContent::SecurityOccupied
        | TileContent::AmenityOccupied => {
            // This is part of a multi-tile structure, find its anchor
            if let Some(tile) = grid.get_tile(x, y)
                && let Some((anchor_x, anchor_y)) = tile.anchor_pos
            {
                let anchor_content = grid.get_content(anchor_x, anchor_y);
                // Recursively check the anchor
                return determine_sell_target(grid, anchor_x, anchor_y, anchor_content);
            }
            // Fallback
            (None, (1, 1), (0.0, 0.0))
        }
        TileContent::BoosterPad => {
            let world_pos = SiteGrid::grid_to_world(x, y);
            (Some(true), (1, 1), (world_pos.x, world_pos.y))
        }
        TileContent::ChargerPad | TileContent::Lot => {
            // These are other tile types that shouldn't normally be encountered
            // or have specific handling elsewhere
            (None, (1, 1), (0.0, 0.0))
        }
        // Gas station locked infrastructure - cannot sell
        TileContent::StoreWall
        | TileContent::StoreEntrance
        | TileContent::Storefront
        | TileContent::PumpIsland
        | TileContent::Canopy
        | TileContent::FuelCap
        | TileContent::DumpsterPad
        | TileContent::DumpsterOccupied
        | TileContent::CanopyShadow
        | TileContent::CanopyColumn
        | TileContent::GasStationSign
        | TileContent::Bollard
        | TileContent::WheelStop
        | TileContent::StreetTree
        | TileContent::LightPole
        | TileContent::AsphaltWorn
        | TileContent::AsphaltSkid
        // Site-specific locked infrastructure - cannot sell
        | TileContent::GarageFloor
        | TileContent::GaragePillar
        | TileContent::MallFacade
        | TileContent::ReservedSpot
        | TileContent::OfficeBackdrop
        | TileContent::LoadingZone
        | TileContent::Concrete
        | TileContent::Planter => {
            // Protected infrastructure - cannot sell
            let world_pos = SiteGrid::grid_to_world(x, y);
            (Some(false), (1, 1), (world_pos.x, world_pos.y))
        }
    }
}

/// Find the anchor position for a tile (handles both anchor and occupied tiles)
fn find_anchor(grid: &SiteGrid, x: i32, y: i32, content: TileContent) -> (i32, i32) {
    if content.is_anchor() {
        (x, y)
    } else if let Some(tile) = grid.get_tile(x, y) {
        tile.anchor_pos.unwrap_or((x, y))
    } else {
        (x, y)
    }
}

/// Keyboard shortcuts for build mode
pub fn build_keyboard_shortcuts(
    mut build_state: ResMut<BuildState>,
    keyboard: Res<ButtonInput<KeyCode>>,
) {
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
    if keyboard.just_pressed(KeyCode::Escape) {
        build_state.selected_tool = BuildTool::Select;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::data::tiled_loader::{build_site_grid_from_map, extract_template_from_map};
    use crate::resources::{SiteArchetype, SiteId, create_northstar_grid};
    use bevy::ecs::system::SystemState;
    use bevy_ecs_tiled::prelude::tiled;

    #[test]
    fn installed_price_and_cash_gate_match_the_actual_number_of_leads() {
        use crate::systems::northstar_movement::queue_test::load_site;
        let kit = Kit {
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
        ] {
            let mut world = World::new();
            let mut state = SystemState::<Query<&Transformer>>::new(&mut world);
            let transformers = state.get(&world);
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
        let transformers = state.get(&world);
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("assets/maps");
        for (file, count) in [
            ("01_first_street.tmx", 8),
            ("02_quick_charge_express.tmx", 2),
            ("03_central_fleet_plaza.tmx", 24),
            ("04_scooter_alley.tmx", 36),
            ("05_breakwater_marina.tmx", 12),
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
