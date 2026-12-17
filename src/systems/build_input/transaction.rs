//! Resolve one build action at the point of use. A preview is never permission
//! to charge later, since another action can change the balance or the grid.
use super::{BuildState, BuildTool, GameState, Kit, Query, SiteGrid, TileContent, Transformer};
use crate::{
    resources::{Equipment, SiteState},
    systems::garage::Purchase,
};

struct Placement {
    item: Equipment,
    target: (i32, i32),
    pad: (i32, i32),
    kit: Kit,
    price: i32,
}

impl Placement {
    /// Resolve the actual installation location. A pad click installs a
    /// charger on its linked bay, and a canopy can cover more than one pad.
    fn quote(tool: BuildTool, kit: Kit, grid: &SiteGrid, x: i32, y: i32) -> Option<Self> {
        let item = tool.equipment()?;
        let mut target = (x, y);
        let mut price = kit.price(tool);
        match item {
            Equipment::Charger(model) => {
                target = grid.charger_bay_for_pad(x, y)?;
                if !grid.accepts_charger(target, kit.wiring.configure(model)) {
                    return None;
                }
            }
            Equipment::Canopy => {
                let preview = grid.preview_photovoltaic_canopy_at(x, y).ok()?;
                target = preview.anchor_bay_pos;
                price = BuildTool::canopy_cost_for_span(preview.span_chargers);
            }
            Equipment::Booster => {
                let tile = grid.get_tile(x, y)?;
                if !grid.is_valid(x, y)
                    || tile.content != TileContent::Lot
                    || tile.charger_type.is_some()
                {
                    return None;
                }
            }
            _ => grid
                .can_place_footprint(x, y, tool.structure_size()?)
                .ok()?,
        }
        Some(Self {
            item,
            target,
            pad: (x, y),
            kit,
            price,
        })
    }

    fn install(self, site: &mut SiteState) -> Result<(), String> {
        let (x, y) = self.target;
        let grid = &mut site.grid;
        match self.item {
            Equipment::Charger(model) => {
                let (pad, kit) = (self.pad, self.kit);
                let model = kit.wiring.configure(model);
                grid.place_charger(x, y, model)?;
                site.pending_charger_kits.push(Purchase { pad, model, kit });
                if model.has_built_in_video_ads() {
                    site.pending_video_ad_chargers.insert(pad);
                }
                Ok(())
            }
            Equipment::Transformer(kva) => grid.place_transformer(x, y, kva),
            Equipment::Solar => grid.place_solar(x, y),
            Equipment::Canopy => grid.place_photovoltaic_canopy(x, y).map(|_| ()),
            Equipment::Battery => grid.place_battery(x, y),
            Equipment::Security => grid.place_security_system(x, y),
            Equipment::Booster => {
                grid.set_tile_content(x, y, TileContent::BoosterPad);
                Ok(())
            }
            Equipment::Amenity(kind) => grid.place_amenity(x, y, kind),
        }
    }
}

/// Stage the service shift on a copy of its new lot. This infrequent bulk
/// purchase must open as a working site or leave every tile and charge alone.
pub fn buy_opening(
    site: &mut SiteState,
    game: &mut GameState,
    orders: impl IntoIterator<Item = (BuildTool, (i32, i32))>,
) -> Result<(), &'static str> {
    let mut staged = site.clone();
    let mut total = 0i32;
    for (tool, (x, y)) in orders {
        let offer = Placement::quote(tool, Kit::default(), &staged.grid, x, y)
            .ok_or("Not enough space for the starter equipment.")?;
        total = total
            .checked_add(offer.price)
            .ok_or("Starter price is out of range.")?;
        offer
            .install(&mut staged)
            .map_err(|_| "Starter equipment could not be installed.")?;
    }
    if total == 0 || !staged.grid.validate_for_open().can_open {
        return Err("This site is not ready to open.");
    }
    if !game.try_spend_build(total) {
        return Err("Insufficient funds for a service shift.");
    }
    *site = staged;
    Ok(())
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
    Placement::quote(*tool, kit, grid, x, y)
        .is_some_and(|offer| game_state.can_afford_build(offer.price))
}

/// Apply exactly one click. Only a successful action consumes a drag tile.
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
    if tool == BuildTool::Sell {
        let Ok(item) = site.grid.remove_equipment(x, y) else {
            return;
        };
        if matches!(item.equipment, Equipment::Charger(_)) {
            site.pending_video_ad_chargers.remove(&item.anchor);
            site.pending_charger_kits.retain(|p| p.pad != item.anchor);
        }
        let basis = item.cost_basis(|entity| {
            transformers
                .get(entity)
                .is_ok_and(|t| t.site_id == site.id && t.destroyed)
        });
        if basis > 0 {
            game_state.refund_build(basis);
        }
    } else {
        let Some(offer) = Placement::quote(tool, kit, &site.grid, x, y) else {
            return;
        };
        if !game_state.try_build(offer.price, || offer.install(site).is_ok()) {
            return;
        }
    }
    build_state.last_placed_tile = Some((x, y));
}
