//! Ground survey marks for scarce construction sites. Use the *same*
//! bottom-left anchor and validation as the pointer, including the budget.
//! These decals have no colliders and never change the source grid.
use super::*;
use bevy::light::NotShadowCaster;
use kilowatt_tycoon::{
    resources::{BuildTool, SiteState},
    ui::PlacementGuide,
};

#[derive(Default)]
pub(super) struct Survey {
    active: Option<(SiteId, u64, BuildTool)>,
    root: Option<Entity>,
}

impl Survey {
    #[allow(clippy::too_many_arguments)]
    pub(super) fn update(
        &mut self,
        scene: &Scene,
        site: Option<&SiteState>,
        tool: BuildTool,
        guide: &PlacementGuide,
        commands: &mut Commands,
        meshes: &mut Assets<Mesh>,
        materials: &mut Assets<StandardMaterial>,
    ) {
        // The charger tool has its own pluses, canopy spans and sell already
        // have a contextual outline on hover. Never show a competing marker.
        let selected = site.filter(|s| {
            scene.active
                && (tool == BuildTool::RfBooster || tool.structure_size().is_some())
                && !guide.anchors(s, tool).is_empty()
        });
        let key = selected.map(|s| (s.id, s.grid.revision, tool));
        if key == self.active {
            return;
        }
        self.active = key;
        if let Some(root) = self.root.take() {
            commands.entity(root).try_despawn();
        }
        let Some(site) = selected else { return };
        let mut marks = Batch::default();
        let valid: std::collections::BTreeSet<_> =
            guide.anchors(site, tool).iter().copied().collect();
        for &(x, y) in &valid {
            let p = scene.map(site.world_offset() + SiteGrid::grid_to_world(x, y));
            anchor(&mut marks, p, |dx, dy| valid.contains(&(x + dx, y + dy)));
        }
        if let Some(mesh) = marks.0 {
            self.root = Some(
                commands
                    .spawn((
                        Name::new("Available construction anchors"),
                        Mesh3d(meshes.add(mesh)),
                        MeshMaterial3d(materials.add(StandardMaterial {
                            base_color: Color::srgba(0.29, 1., 0.73, 0.82),
                            unlit: true,
                            alpha_mode: AlphaMode::Blend,
                            ..default()
                        })),
                        NotShadowCaster,
                    ))
                    .id(),
            );
        }
    }
}

// Sparse sites get brackets at every available tile. On large uninterrupted
// fields merge the brackets into a boundary and keep just the centre dots.
fn anchor(marks: &mut Batch, p: Vec3, neighbor: impl Fn(i32, i32) -> bool) {
    let mut tick = |x: f32, z: f32, a: f32, b: f32| {
        marks.add(
            Rectangle::new(a, b).into(),
            p + vec3(x, 0.153, z),
            Vec3::ONE,
            Quat::from_rotation_x(-std::f32::consts::FRAC_PI_2),
            0xffffff,
        );
    };
    tick(0., 0., 0.39, 0.39);
    for s in [-1, 1] {
        let offset = s as f32 * 1.853;
        if !neighbor(s, 0) {
            tick(offset, 0., 0.126, 3.65);
        }
        if !neighbor(0, s) {
            tick(0., -offset, 3.65, 0.126);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use bevy_ecs_tiled::prelude::tiled;
    use kilowatt_tycoon::data::build_site_grid_from_map;

    use kilowatt_tycoon::{resources::GameState, systems::build_input::validate_placement};

    fn anchors(
        grid: &SiteGrid,
        tool: BuildTool,
        game: &GameState,
    ) -> std::collections::BTreeSet<(i32, i32)> {
        grid.iter_tiles()
            .map(|(xy, _)| xy)
            .filter(|&(x, y)| validate_placement(&tool, grid, game, x, y))
            .collect()
    }

    #[test]
    fn actual_map_anchors_and_docking_space() {
        use BuildTool::*;
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("assets/maps");
        let game = GameState {
            cash: 1_000_000.,
            ..default()
        };
        for (file, road, pads, equipment) in [
            ("01_first_street.tmx", 11, 8, [73, 56, 42, 13, 12, 54]),
            ("02_quick_charge_express.tmx", 11, 2, [1, 0, 0, 0, 0, 101]),
            (
                "03_central_fleet_plaza.tmx",
                10,
                24,
                [261, 252, 224, 189, 182, 218],
            ),
            ("04_scooter_alley.tmx", 2, 36, [36, 30, 1, 0, 0, 2]),
            ("05_breakwater_marina.tmx", 2, 12, [47, 40, 15, 8, 4, 4]),
            ("06_dirtworks_depot.tmx", 3, 6, [79, 70, 40, 5, 0, 0]),
            ("07_frostpeak_resort.tmx", 2, 10, [92, 76, 20, 1, 0, 0]),
            ("08_canal_street.tmx", 12, 4, [16, 12, 6, 0, 0, 36]),
        ] {
            let map = tiled::Loader::new().load_tmx_map(root.join(file)).unwrap();
            let grid = build_site_grid_from_map(&map, (0, road), (map.width as i32 - 1, road));
            let charger = if file.starts_with("06") {
                ChargerDCFC350
            } else {
                ChargerL2
            };
            assert_eq!(anchors(&grid, charger, &game).len(), pads, "{file}");
            let tools = [
                Transformer500kVA,
                SolarCanopy,
                AmenityWifiRestrooms,
                AmenityLoungeSnacks,
                AmenityRestaurant,
                RfBooster,
            ];
            assert_eq!(
                tools.map(|tool| anchors(&grid, tool, &game).len()),
                equipment,
                "{file}"
            );
            for (x, y) in grid.get_parking_bays() {
                let (dx, dy) = grid.get_content(x, y).charger_offset().unwrap();
                assert_eq!(grid.get_content(x + dx, y + dy), ChargerPad);
                // Test both orientations of the industrial back-to-back banks.
                if file.starts_with("03") {
                    assert!(
                        stall_extent(&grid, x, y, SiteArchetype::FleetDepot).1 > 7.19,
                        "{x},{y}"
                    );
                }
            }
        }
    }
}
