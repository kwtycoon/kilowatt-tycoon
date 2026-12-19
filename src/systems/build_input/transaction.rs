//! Resolve one build action at the point of use. A preview is never permission
//! to charge later, since another action can change the balance or the grid.
#[cfg(feature = "graphics")]
use super::{BuildState, Query, Transformer};
use super::{BuildTool, GameState, Kit, SiteGrid};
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
                if !grid.can_place_booster(x, y) {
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
        let item = match self.item {
            Equipment::Charger(model) => Equipment::Charger(self.kit.wiring.configure(model)),
            other => other,
        };
        site.grid.install(x, y, item)?;
        if let Equipment::Charger(model) = item {
            let pad = self.pad;
            site.pending_charger_kits.push(Purchase {
                pad,
                model,
                kit: self.kit,
            });
            if model.has_built_in_video_ads() {
                site.pending_video_ad_chargers.insert(pad);
            }
        }
        Ok(())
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
#[cfg(feature = "graphics")]
pub(crate) fn try_place_tile(
    build_state: &mut BuildState,
    game_state: &mut GameState,
    site: &mut SiteState,
    kit: Kit,
    transformers: &Query<&Transformer>,
    x: i32,
    y: i32,
) {
    let id = site.id;
    if transact(
        build_state.selected_tool,
        game_state,
        site,
        kit,
        (x, y),
        |entity| {
            transformers
                .get(entity)
                .ok()
                .filter(|t| t.site_id == id)
                .map_or((false, false), |t| (t.on_fire || t.destroyed, t.destroyed))
        },
    ) {
        build_state.last_placed_tile = Some((x, y));
    }
}

/// The same atomic build or resale, with equipment condition read from
/// the world that owns the lot. No UI resources are required by the host.
pub(crate) fn transact(
    tool: BuildTool,
    game_state: &mut GameState,
    site: &mut SiteState,
    kit: Kit,
    (x, y): (i32, i32),
    damage: impl Fn(bevy::prelude::Entity) -> (bool, bool),
) -> bool {
    if tool == BuildTool::Sell {
        // Handle a sale before the first power update of a restored site.
        if let Some(item) = site.grid.sale_target(x, y)
            && let Some(entity) = item.transformer
            && damage(entity).0
        {
            site.grid.record_transformer_failure(item.anchor);
        }
        let Ok(item) = site.grid.remove_equipment(x, y) else {
            return false;
        };
        if matches!(item.equipment, Equipment::Charger(_)) {
            site.pending_video_ad_chargers.remove(&item.anchor);
            site.pending_charger_kits.retain(|p| p.pad != item.anchor);
        }
        let basis = crate::resources::site_grid::cost_basis(item, |entity| damage(entity).1);
        if basis > 0 {
            game_state.refund_build(basis);
        }
    } else {
        let Some(offer) = Placement::quote(tool, kit, &site.grid, x, y) else {
            return false;
        };
        if !game_state.try_build(offer.price, || offer.install(site).is_ok()) {
            return false;
        }
    }
    true
}
