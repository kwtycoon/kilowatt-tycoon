//! One equipment edit spans the campaign and the physical station. Validate
//! the purchase against copies and finish the entire refit before publishing
//! the ledger, installation and operator target.
use super::*;
use kwt_server::ChargerSetup;

/// Only a solo save can have orders waiting for its scene to spawn equipment.
/// A connected host always commits them in the same tick as the purchase.
pub(super) fn settled(site: &SiteState) -> bool {
    site.pending_charger_kits.is_empty() && site.pending_video_ad_chargers.is_empty()
}

pub(super) fn build(
    network: &mut Network,
    site: &mut SiteState,
    hero: &mut Hero,
    game: &mut GameState,
    tool: BuildTool,
    tile: (i32, i32),
    kit: Kit,
) -> Result<(), &'static str> {
    if !settled(site)
        || kit.finish > 2
        || (tool.charger_model().is_some() && !Wiring::choices(tool).contains(&kit.wiring))
        || !site.grid.is_valid(tile.0, tile.1)
    {
        return Err("invalid build selection");
    }
    let id = site.id.0;
    let station = network.sites.get(&id).ok_or("unknown site")?;
    if tool == BuildTool::Sell
        && let Some(bank) = station
            .site()
            .grid
            .sale_target(tile.0, tile.1)
            .and_then(|item| item.transformer)
            .and_then(|e| station.world().get::<Transformer>(e))
        && bank.on_fire
    {
        return Err("wait for the fire crew before removing this transformer");
    }
    let mut lot = site.clone();
    lot.grid = station.site().grid.clone();
    let mut ledger = game.clone();
    let damage = |e| {
        station
            .world()
            .get::<Transformer>(e)
            .map_or((false, false), |t| (t.on_fire || t.destroyed, t.destroyed))
    };
    if !transaction::transact(tool, &mut ledger, &mut lot, kit, tile, damage) {
        return Err("unavailable placement or insufficient funds");
    }

    let installation = station
        .site()
        .installation
        .checked_add(1)
        .ok_or("too many equipment changes")?;
    let mut cabinets = Vec::new();
    for purchase in lot.pending_charger_kits.drain(..) {
        let advertising = lot.pending_video_ad_chargers.remove(&purchase.pad) && {
            use rand::{Rng, SeedableRng};
            // Keep one reproducible fill decision for this installation.
            let seed = station.config.seed ^ (u64::from(id) << 32) ^ installation;
            rand::rngs::StdRng::seed_from_u64(seed).random::<f32>()
                < lot.service_strategy.advertiser_interest_probability()
        };
        cabinets.push(ChargerSetup {
            pad: purchase.pad,
            model: purchase.model,
            finish: purchase.kit.finish,
            swivel: purchase.kit.swivel,
            video_ad_enabled: advertising,
        });
    }
    if !settled(&lot) {
        return Err("unmatched equipment order");
    }
    network.refit_with(id, lot.grid, &cabinets)?;
    // No fallible pad, entity or equipment lookups after this point.
    let station = &network.sites[&id];
    lot.grid = station.site().grid.clone();
    hero.check_target(station);
    lot.charger_count = station.site().pads.len();
    lot.service_strategy.sync_from_grid(&lot.grid);
    *site = lot;
    *game = ledger;
    Ok(())
}
