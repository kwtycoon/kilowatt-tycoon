//! Only the private copy of a rented grid is resized. In particular, authored
//! pad coordinates in an existing host's snapshot remain valid.
use super::*;
use std::sync::LazyLock;

#[derive(Deserialize)]
pub(in crate::live) struct Layout {
    pub id: String,
    pub name: String,
    pub description: String,
    pub map: SiteArchetype,
    pub photo: String,
    pub sample: usize,
    pub adaptive: bool,
}

pub(in crate::live) fn catalog() -> &'static [Layout] {
    static CATALOG: LazyLock<Vec<Layout>> = LazyLock::new(|| {
        serde_json::from_str(include_str!("../../../../assets/js/site/layouts.json"))
            .expect("valid built-in site catalog")
    });
    &CATALOG
}

impl Layout {
    pub(in crate::live) fn explore(&self, commands: &mut Commands) {
        commands.insert_resource(self.example(self.sample).opening());
    }

    pub(super) fn example(&self, count: usize) -> Seed {
        let rows = (1..=count)
            .map(|slot| {
                use SiteArchetype::*;
                let kw = match self.map {
                    ParkingLot if self.id != "curbside" && slot % 2 == 0 => 50.,
                    GasStation if slot % 2 == 0 => 350.,
                    GasStation | FleetDepot => 150.,
                    Dirtworks => 1000.,
                    _ => 11.5,
                };
                let dc = kw > 22.;
                let plug = match self.map {
                    Dirtworks => "MCS",
                    _ if dc => "IEC_62196_T1_COMBO",
                    _ => "IEC_62196_T1",
                };
                let occupied = match self.map {
                    FleetDepot => slot % 4 == 1,
                    _ => slot % 3 == 1,
                };
                Row {
                    slot,
                    uid: format!("{}-{slot:02}", if dc { "DC" } else { "AC" }),
                    status: if occupied { "CHARGING" } else { "AVAILABLE" }.into(),
                    dc,
                    capacity: kw * 1000.,
                    leads: vec![plug.into()],
                    soc: occupied.then_some(40.),
                    ..default()
                }
            })
            .collect();
        Seed {
            layout: self.id.clone(),
            name: self.name.clone(),
            hero: CharacterKind::Mallard,
            rows,
            pads: vec![],
            transformer_kva: None,
            traffic: None,
        }
    }
}

pub(super) fn fit(grid: &mut SiteGrid, layout: &str, count: usize) {
    use TileContent::*;
    if layout == "curbside" {
        *grid = street(count);
        return;
    }
    let rows = match layout {
        "first-street" => [(4, ParkingBaySouth), (8, ParkingBaySouth)],
        "quick-charge" => [(3, ParkingBaySouth), (6, ParkingBayNorth)],
        "fleet-depot" => [(15, ParkingBaySouth), (18, ParkingBayNorth)],
        _ => return,
    };
    let extra = count.saturating_sub(grid.get_parking_bays().len());
    if extra == 0 {
        return;
    }

    // Keep a continuous public road and the same entrance. Leave a service
    // strip for additional transformers and a clear aisle around each row.
    let left = grid.width;
    let lanes = extra.div_ceil(2) as i32;
    let road = grid.entry_pos.1;
    grid.width += lanes * 2 + 2;
    grid.set_tile_content(grid.exit_pos.0, grid.exit_pos.1, Road);
    for x in left..grid.width {
        for y in 0..grid.height {
            let tile = if y == road || y == road + 1 {
                Road
            } else if (layout == "fleet-depot" && y > road) || (layout != "fleet-depot" && y >= 2) {
                Lot
            } else {
                Grass
            };
            grid.set_tile_content(x, y, tile);
        }
    }
    grid.exit_pos = (grid.width - 1, road);
    grid.set_tile_content(grid.exit_pos.0, road, Exit);
    for i in 0..extra {
        let x = left + 1 + 2 * (i / 2) as i32;
        let (y, direction) = rows[i % 2];
        grid.set_tile_content(x, y, direction);
    }
}

pub(super) fn street_order(pos: &Position) -> (i32, i32, i32) {
    ((pos.bay.0 - 6) / 8, pos.bay.1, pos.bay.0)
}

// Parallel spaces share a two-lane side street. Each post occupies the
// end of its own parking pocket, leaving the footway and driving lanes free.
fn street(count: usize) -> SiteGrid {
    use TileContent::*;
    let blocks = count.div_ceil(8).max(1) as i32;
    let pairs = count.div_ceil(2).clamp(2, 4) as i32;
    let mut grid = SiteGrid::new(16 + (blocks - 1) * 8, 6 + pairs * 4);
    // Reserve both building frontages. A clear end of each block holds
    // utilities, without consuming either of the parking or walking lanes.
    for y in 3..3 + ((grid.entry_pos.1 - 3) / 3) * 3 {
        for x in 1..=4 {
            grid.set_tile_content(x, y, OfficeBackdrop);
            grid.set_tile_content(grid.width - 1 - x, y, OfficeBackdrop);
        }
    }
    for block in 0..blocks {
        let left = 6 + 8 * block;
        for y in 1..grid.entry_pos.1 {
            for x in left..=left + 3 {
                grid.set_tile_content(x, y, Lot);
            }
            for x in [left - 1, left + 4] {
                grid.set_tile_content(
                    x,
                    y,
                    match y % 8 {
                        2 | 6 => StreetTree,
                        4 => LightPole,
                        _ => Sidewalk,
                    },
                );
            }
        }
        for i in 0..(count - block as usize * 8).min(8) {
            let y = 4 + 4 * (i / 2) as i32;
            if i % 2 == 0 {
                grid.set_tile_content(left, y, ParkingBaySouth);
            } else {
                grid.set_tile_content(left + 3, y, ParkingBayNorth);
            }
        }
    }
    grid
}

// F6 normally shows only the authored Tiled map. Cover the generated part
// with the same tile art, attached to the temporary station's root.
pub(super) fn overhead(
    mut commands: Commands,
    pending: Res<Pending>,
    sites: Res<MultiSiteManager>,
    assets: Res<AssetServer>,
) {
    use TileContent::*;
    let Some(site) = sites.get_site(pending.site) else {
        return;
    };
    let Some(root) = site.root_entity else { return };
    let grid = &site.grid;
    if pending.generated_from >= grid.width {
        return;
    }
    commands.entity(root).with_children(|parent| {
        for x in pending.generated_from..grid.width {
            for y in 0..grid.height {
                let tile = match grid.get_content(x, y) {
                    Road | Entry | Exit if y == grid.entry_pos.1 => "road_lane_bottom",
                    Road | Entry | Exit => "road_lane_top",
                    ParkingBayNorth => "parking_bay_north",
                    ParkingBaySouth => "parking_bay",
                    OfficeBackdrop => "office_backdrop",
                    LightPole => "light_pole",
                    StreetTree => "street_tree",
                    Sidewalk => "brick_sidewalk",
                    Grass => "grass",
                    Lot if pending.generated_from == 0 => "street_road",
                    _ => "asphalt_clean",
                };
                parent.spawn((
                    Sprite {
                        image: assets.load(format!("world/tiles/tile_{tile}.png")),
                        custom_size: Some(Vec2::splat(TILE_SIZE)),
                        ..default()
                    },
                    Transform::from_translation(SiteGrid::grid_to_world(x, y).extend(-0.5)),
                ));
            }
        }
    });
}
