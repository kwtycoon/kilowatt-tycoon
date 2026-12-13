//! Full-size samples of non-charger equipment. The placement system alone
//! owns spending and changes to the active site.
use super::*;
use crate::live::{hud::addon_tile, scenery, terrain};
use kilowatt_tycoon::resources::ChargerPadType;

/// Where the construction cursor belongs, even when the terrain or budget
/// disallows the purchase. Only a valid target gets a model.
pub(super) struct Layout {
    pub center: Vec2,
    pub dimensions: (i32, i32),
    pub valid: bool,
    pub model: Option<(DisplayStructure, Quat)>,
}

pub(super) fn layout(
    tool: BuildTool,
    grid: &SiteGrid,
    game: &GameState,
    x: i32,
    y: i32,
    kit: Kit,
) -> Layout {
    let valid = validate_placement_with_kit(&tool, grid, game, x, y, kit);
    let mut anchor = (x, y);
    let mut dimensions = tool.footprint_size().dimensions();
    let mut rotation = Quat::IDENTITY;
    let has_model = if tool == BuildTool::PhotovoltaicCanopy {
        if let Ok(cover) = grid.preview_photovoltaic_canopy_at(x, y) {
            anchor = cover.footprint_anchor();
            dimensions = cover.footprint_dimensions();
            // The canonical sample faces +Z with the bay south of the pad.
            if cover.anchor_bay_pos.1 > anchor.1 {
                rotation = Quat::from_rotation_y(std::f32::consts::PI);
            }
            true
        } else {
            false
        }
    } else {
        addon_tile(tool).is_some()
    };
    Layout {
        center: SiteGrid::footprint_center(anchor.0, anchor.1, dimensions.0, dimensions.1),
        dimensions,
        valid,
        model: (valid && has_model).then_some((DisplayStructure(tool), rotation)),
    }
}

impl DisplayStructure {
    pub(super) fn spawn(
        self,
        parent: &mut ChildSpawnerCommands,
        meshes: &mut Assets<Mesh>,
        materials: &mut Assets<StandardMaterial>,
        server: &AssetServer,
    ) {
        if let Some(tile) = addon_tile(self.0) {
            scenery::bake(
                terrain::catalog_block(tile, self.0.transformer_kva().unwrap_or_default()),
                parent,
                meshes,
                materials,
                server,
            );
        } else {
            // Build only the new roof on a disposable pair. The real roof
            // builder provides the exact offset from the bay and lamp mounts.
            debug_assert_eq!(self.0, BuildTool::PhotovoltaicCanopy);
            let mut pair = SiteGrid::new(1, 2);
            pair.set_tile_content(0, 0, TileContent::ParkingBaySouth);
            pair.set_tile_content(0, 1, TileContent::Lot);
            pair.place_charger(0, 0, ChargerPadType::DCFC150).unwrap();
            pair.place_photovoltaic_canopy(0, 0).unwrap();
            terrain::catalog_canopy(
                &pair,
                |_, y| Vec3::Z * (0.5 - y as f32) * SiteProjection::TILE_METERS,
                parent,
                meshes,
                materials,
                server,
            );
        }
    }
}

/// Avoid adding light sources or cutaway occluders from a hovered roof.
/// Run once, immediately after the sample is built and before propagation.
pub(super) fn isolate(
    mut commands: Commands,
    added: Query<Entity, Added<DisplayStructure>>,
    children: Query<&Children>,
) {
    for root in &added {
        for child in children.iter_descendants(root) {
            commands
                .entity(child)
                .remove::<(PointLight, terrain::Obstacle)>()
                .insert(NotShadowCaster);
        }
    }
}

// A green perimeter leaves the surface and equipment labels unobscured.
pub(super) fn outline(areas: &mut Vec<Footprint>, base: Footprint) {
    let width = 0.139;
    for side in [-1., 1.] {
        for (dir, span) in [(Vec2::X, Vec2::Y), (Vec2::Y, Vec2::X)] {
            let edge = dir * (base.size - Vec2::splat(width)) * (0.5 * side);
            areas.push(Footprint {
                center: base.center + vec3(edge.x, 0., edge.y),
                size: dir * width + span * base.size,
                material: base.material.clone(),
            });
        }
    }
}

pub(super) struct Sample {
    root: Entity,
    model: DisplayStructure,
    pose: Option<Transform>,
}

impl Sample {
    pub(super) fn update(
        previous: Option<Self>,
        selected: BuildTool,
        target: Option<(DisplayStructure, Transform)>,
        commands: &mut Commands,
        spawn: impl FnOnce(DisplayStructure, &mut ChildSpawnerCommands),
    ) -> Option<Self> {
        // Reuse the assembled geometry while moving the pointer. Release
        // the entire tree when the player leaves placement or changes tool.
        if let Some(mut sample) = previous {
            if sample.model.0 == selected {
                let next = target.map(|(_, pose)| pose);
                if next != sample.pose {
                    let mut root = commands.entity(sample.root);
                    if let Some(pose) = next {
                        root.insert((pose, Visibility::Inherited));
                    } else {
                        root.insert(Visibility::Hidden);
                    }
                    sample.pose = next;
                }
                return Some(sample);
            }
            commands.entity(sample.root).try_despawn();
        }
        let (model, pose) = target?;
        debug_assert_eq!(selected, model.0);
        let root = commands
            .spawn((
                Name::new("Structure placement preview"),
                model,
                pose,
                Visibility::Inherited,
            ))
            .with_children(|p| spawn(model, p))
            .id();
        Some(Self {
            root,
            model,
            pose: Some(pose),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use BuildTool::*;

    fn funded() -> GameState {
        GameState {
            cash: 1_000_000.,
            ..default()
        }
    }

    #[test]
    fn ground_samples_cover_the_exact_tiles_only_while_valid() {
        let game = funded();
        let bankrupt = GameState {
            cash: 0.,
            ..default()
        };
        let offset = vec2(-1248., 4704.);
        let map = SiteProjection {
            center: SiteGrid::grid_to_world(1, 2) + offset,
        };
        for &tool in BuildTool::all_placeables() {
            if tool.is_charger() || tool == PhotovoltaicCanopy {
                continue;
            }
            let mut grid = SiteGrid::new(11, 10);
            if tool == RfBooster {
                grid.set_tile_content(1, 2, TileContent::Lot);
            }
            let before = grid.revision;
            let target = layout(tool, &grid, &game, 1, 2, Kit::default());
            let (model, rot) = target.model.unwrap_or_else(|| panic!("expected {tool:?}"));
            assert_eq!(model.0, tool);
            assert_eq!(rot, Quat::IDENTITY);
            let (w, d) = addon_tile(tool)
                .unwrap()
                .structure_size()
                .map_or((1, 1), |s| s.dimensions());
            assert_eq!(target.dimensions, (w, d));
            assert_eq!(
                map.scene(target.center + offset, 0.),
                vec3(2. * (w - 1) as f32, 0., -2. * (d - 1) as f32)
            );
            assert!(
                layout(tool, &grid, &bankrupt, 1, 2, Kit::default())
                    .model
                    .is_none()
            );
            assert!(
                layout(tool, &grid, &game, 10, 9, Kit::default())
                    .model
                    .is_none()
            );
            assert_eq!(before, grid.revision);
            grid.set_tile_content(w, d + 1, TileContent::BatteryPad);
            assert!(
                layout(tool, &grid, &game, 1, 2, Kit::default())
                    .model
                    .is_none()
            );
        }
    }

    #[test]
    fn roof_hover_uses_either_half_of_a_free_charger_pair_in_both_directions() {
        let game = funded();
        for (bay, dy) in [
            (TileContent::ParkingBaySouth, 1),
            (TileContent::ParkingBayNorth, -1),
        ] {
            let mut grid = SiteGrid::new(8, 9);
            grid.set_tile_content(2, 3, bay);
            grid.set_tile_content(2, 3 + dy, TileContent::Lot);
            let hover =
                |g: &SiteGrid, y| layout(PhotovoltaicCanopy, g, &game, 2, y, Kit::default());
            assert!(hover(&grid, 3).model.is_none());
            grid.place_charger(2, 3, ChargerPadType::DCFC150).unwrap();
            let map = SiteProjection {
                center: SiteGrid::grid_to_world(2, 3),
            };
            for y in [3, 3 + dy] {
                let target = hover(&grid, y);
                let (model, rot) = target.model.unwrap();
                assert_eq!(target.dimensions, (1, 2));
                assert_eq!(model.0, PhotovoltaicCanopy);
                let pivot = map.scene(target.center, 0.);
                assert!((pivot + rot * Vec3::Z * 2.).length() < 1e-5);
                let pad = map.scene(SiteGrid::grid_to_world(2, 3 + dy), 0.);
                assert!((pivot - rot * Vec3::Z * 2.).distance(pad) < 1e-5);
            }
            assert_eq!(grid.total_solar_kw, 0.);
            assert!(grid.photovoltaic_canopies.is_empty());
            grid.place_photovoltaic_canopy(2, 3).unwrap();
            assert!(hover(&grid, 3).model.is_none());
            assert!(hover(&grid, 3 + dy).model.is_none());
        }
    }

    #[test]
    fn samples_are_passive_reused_hidden_and_released_with_the_tool() {
        let mut app = App::new();
        app.add_systems(Update, isolate);
        let mut sample = None;
        let mut move_cursor = |app: &mut App, tool, at: Option<Vec3>| {
            let target = at.map(|p| (DisplayStructure(tool), Transform::from_translation(p)));
            sample = Sample::update(
                sample.take(),
                tool,
                target,
                &mut app.world_mut().commands(),
                |_, parent| {
                    parent.spawn(PointLight::default());
                },
            );
            app.world_mut().flush();
            app.update();
            sample.as_ref().map(|s| s.root)
        };
        let id = move_cursor(&mut app, BatteryStorage, Some(Vec3::ZERO)).unwrap();
        let child = app.world().get::<Children>(id).unwrap()[0];
        assert!(app.world().get::<PointLight>(child).is_none());
        assert!(app.world().get::<NotShadowCaster>(child).is_some());
        assert_eq!(move_cursor(&mut app, BatteryStorage, None), Some(id));
        assert_eq!(app.world().get::<Visibility>(id), Some(&Visibility::Hidden));
        assert_eq!(
            move_cursor(&mut app, BatteryStorage, Some(Vec3::X)),
            Some(id)
        );
        assert_eq!(
            app.world().get::<Visibility>(id),
            Some(&Visibility::Inherited)
        );
        assert_eq!(
            app.world().get::<Transform>(id).unwrap().translation,
            Vec3::X
        );
        let next = move_cursor(&mut app, SecuritySystem, Some(Vec3::Z)).unwrap();
        assert_ne!(next, id);
        assert!(app.world().get_entity(id).is_err() && app.world().get_entity(child).is_err());
        assert_eq!(move_cursor(&mut app, Select, None), None);
        assert!(app.world().get_entity(next).is_err());
    }
}
