//! Exercise the player-facing build operation, including rejection and the ledger.
use super::*;
use crate::resources::{EquipmentResale, SiteArchetype, SiteId};
use crate::ui::input::{Button, Interaction};
use bevy::ecs::system::SystemState;

fn empty_site() -> SiteState {
    SiteState::new(
        SiteId(1),
        SiteArchetype::ParkingLot,
        "Depot".into(),
        3000.,
        1.,
        1,
        (16, 12),
    )
}

fn click(
    world: &mut World,
    game: &mut GameState,
    site: &mut SiteState,
    tool: BuildTool,
    pos: (i32, i32),
) -> Option<(i32, i32)> {
    let mut state = SystemState::<Query<&Transformer>>::new(world);
    let mut build = BuildState {
        selected_tool: tool,
        ..default()
    };
    try_place_tile(
        &mut build,
        game,
        site,
        Kit::default(),
        &state.get(world).unwrap(),
        pos.0,
        pos.1,
    );
    game.ledger.verify_cash(game.cash).unwrap();
    build.last_placed_tile
}

#[test]
fn each_transformer_returns_half_its_own_price_from_any_corner() {
    for &tool in BuildTool::all_placeables()
        .iter()
        .filter(|t| t.is_transformer())
    {
        for corner in [(2, 2), (3, 2), (2, 3), (3, 3)] {
            let mut world = World::new();
            let mut game = GameState::default();
            let initial = game.cash;
            let entries = game.ledger.transaction_count();
            let mut site = empty_site();
            assert_eq!(
                click(&mut world, &mut game, &mut site, tool, (2, 2)),
                Some((2, 2))
            );
            let paid = game.cash;
            assert_eq!(paid, initial - tool.cost() as f32);
            assert_eq!(
                click(&mut world, &mut game, &mut site, BuildTool::Sell, corner),
                Some(corner)
            );
            assert_eq!(
                game.cash - paid,
                tool.cost() as f32 / 2.,
                "{tool:?} at {corner:?}"
            );
            assert_eq!(
                click(&mut world, &mut game, &mut site, BuildTool::Sell, corner),
                None
            );
            assert_eq!(game.ledger.transaction_count(), entries + 2);
        }
    }
}

#[test]
fn a_whole_site_uses_the_same_prices_as_individual_sales() {
    let mut site = empty_site();
    site.grid.place_transformer(1, 1, 100.).unwrap();
    site.grid.place_transformer(4, 1, 2500.).unwrap();
    site.grid.place_security_system(7, 1).unwrap();
    site.total_revenue = 1_000.;
    let id = site.id;
    let mut sites = MultiSiteManager::default();
    sites.owned_sites.insert(id, site);
    assert_eq!(
        sites.calculate_site_value(id).unwrap(),
        12_500. + 87_500. + 40_000. + 200.
    );
}

#[test]
fn every_catalog_item_has_one_quote_one_purchase_and_one_resale() {
    use crate::resources::ChargerPadType;
    for &tool in BuildTool::all_placeables() {
        let mut world = World::new();
        let mut game = GameState::default();
        let mut site = empty_site();
        let pos = (5, 6);
        let (x, y) = pos;
        if tool.is_charger() || tool == BuildTool::PhotovoltaicCanopy {
            site.grid
                .set_tile_content(5, 5, TileContent::ParkingBaySouth);
            site.grid.set_tile_content(x, y, TileContent::ChargerPad);
            site.grid.lock_tile(x, y);
            if tool == BuildTool::PhotovoltaicCanopy {
                site.grid
                    .place_charger(5, 5, ChargerPadType::DCFC100)
                    .unwrap();
            }
        } else if tool == BuildTool::RfBooster {
            site.grid.set_tile_content(x, y, TileContent::Lot);
            site.grid.lock_tile(x, y);
        }
        let before = site.grid.equipment_resale(|_| false);
        let surface = site.grid.get_content(x, y);
        let rev = site.grid.revision;
        game.reset_with_cash((tool.cost() - 1) as f32);
        let entries = game.ledger.transaction_count();
        assert!(
            !validate_placement(&tool, &site.grid, &game, x, y),
            "{tool:?}"
        );
        assert_eq!(
            click(&mut world, &mut game, &mut site, tool, pos),
            None,
            "{tool:?}"
        );
        assert_eq!(site.grid.revision, rev);
        assert_eq!(game.ledger.transaction_count(), entries);
        assert!(site.pending_charger_kits.is_empty());
        assert!(site.pending_video_ad_chargers.is_empty());

        game.add_charging_revenue(1.);
        let entries = game.ledger.transaction_count();
        assert!(
            validate_placement(&tool, &site.grid, &game, x, y),
            "{tool:?}"
        );
        assert_eq!(
            click(&mut world, &mut game, &mut site, tool, pos),
            Some(pos),
            "{tool:?}"
        );
        assert_eq!(game.cash, 0., "{tool:?}");
        assert_eq!(game.ledger.transaction_count(), entries + 1);
        assert_eq!(
            site.pending_charger_kits.len(),
            usize::from(tool.is_charger())
        );
        assert_eq!(
            site.pending_video_ad_chargers.contains(&pos),
            tool == BuildTool::ChargerDCFC100
        );
        let refund = tool.cost() as f32 / 2.;
        assert_eq!(
            site.grid.equipment_resale(|_| false),
            before + refund,
            "{tool:?}"
        );
        game.add_charging_revenue(tool.cost() as f32);
        let entries = game.ledger.transaction_count();
        let rev = site.grid.revision;
        assert!(
            !validate_placement(&tool, &site.grid, &game, x, y),
            "{tool:?}"
        );
        assert_eq!(click(&mut world, &mut game, &mut site, tool, pos), None);
        assert_eq!(site.grid.revision, rev);
        assert_eq!(game.ledger.transaction_count(), entries);

        let (w, h) = tool.footprint_size().dimensions();
        let (sx, sy) = if tool.is_charger() {
            (5, 5)
        } else {
            (x + w - 1, y + h - 1)
        };
        let (highlight, dimensions, _) =
            determine_sell_target(&site.grid, sx, sy, site.grid.get_content(sx, sy));
        assert_eq!(highlight, Some(true), "{tool:?}");
        if tool != BuildTool::PhotovoltaicCanopy {
            assert_eq!(dimensions, (w, h), "{tool:?}");
        }
        assert_eq!(
            click(&mut world, &mut game, &mut site, BuildTool::Sell, (sx, sy)),
            Some((sx, sy))
        );
        assert_eq!(game.ledger.transaction_count(), entries + 1);
        assert_eq!(game.cash, tool.cost() as f32 + refund, "{tool:?}");
        assert_eq!(site.grid.equipment_resale(|_| false), before, "{tool:?}");
        assert!(site.pending_charger_kits.is_empty());
        assert!(site.pending_video_ad_chargers.is_empty());
        assert_eq!(site.grid.total_solar_kw, 0.);
        assert_eq!(site.grid.total_battery_kw, 0.);
        assert_eq!(site.grid.total_battery_kwh, 0.);
        if tool.structure_size().is_none() {
            assert_eq!(site.grid.get_content(x, y), surface, "{tool:?}");
            assert!(site.grid.is_tile_locked(x, y));
        }
        assert!(
            validate_placement(&tool, &site.grid, &game, x, y),
            "{tool:?}"
        );
    }
}

#[test]
fn replacement_on_the_same_pad_does_not_inherit_scrap_status() {
    let mut world = World::new();
    let mut game = GameState::default();
    let mut site = empty_site();
    let pos = (3, 4);
    let tool = BuildTool::Transformer1000kVA;
    assert_eq!(
        click(&mut world, &mut game, &mut site, tool, pos),
        Some(pos)
    );
    let old = world
        .spawn(Transformer {
            site_id: site.id,
            grid_pos: pos,
            rating_kva: 1000.,
            destroyed: true,
            ..default()
        })
        .id();
    site.grid.transformers[0].entity = Some(old);
    assert_eq!(site.grid.equipment_resale(|e| e == old), 0.);
    let paid = game.cash;
    let entries = game.ledger.transaction_count();
    assert_eq!(
        click(&mut world, &mut game, &mut site, BuildTool::Sell, pos),
        Some(pos)
    );
    assert_eq!(game.cash, paid);
    assert!(site.grid.transformer_outage());
    assert_eq!(game.ledger.transaction_count(), entries);
    assert_eq!(
        click(&mut world, &mut game, &mut site, tool, pos),
        Some(pos)
    );
    assert!(!site.grid.transformer_outage());
    assert_eq!(site.grid.equipment_resale(|e| e == old), 40_000.);
    assert_eq!(
        click(&mut world, &mut game, &mut site, BuildTool::Sell, pos),
        Some(pos)
    );
    assert_eq!(game.cash, paid - 40_000.);
}

#[test]
fn selling_scenery_or_an_incomplete_footprint_never_clears_the_map() {
    let mut world = World::new();
    let mut game = GameState::default();
    let mut site = empty_site();
    let entries = game.ledger.transaction_count();
    for content in [
        TileContent::OpenWater,
        TileContent::Dock,
        TileContent::ChargerPad,
        TileContent::StreetTree,
        TileContent::Entry,
        TileContent::Lot,
        TileContent::ParkingBaySouth,
        TileContent::SecurityPad,
        TileContent::SolarOccupied,
    ] {
        site.grid.set_tile_content(1, 1, content);
        let rev = site.grid.revision;
        assert_ne!(
            determine_sell_target(&site.grid, 1, 1, content).0,
            Some(true)
        );
        assert_eq!(
            click(&mut world, &mut game, &mut site, BuildTool::Sell, (1, 1)),
            None
        );
        assert_eq!(site.grid.get_content(1, 1), content);
        assert_eq!(site.grid.revision, rev);
    }
    site.grid.place_transformer(4, 4, 500.).unwrap();
    site.grid.lock_tile(5, 5);
    assert_eq!(
        click(&mut world, &mut game, &mut site, BuildTool::Sell, (4, 4)),
        None
    );
    site.grid.unlock_tile(5, 5);
    site.grid.set_tile_content(5, 5, TileContent::Dock);
    assert_eq!(
        click(&mut world, &mut game, &mut site, BuildTool::Sell, (4, 4)),
        None
    );
    assert_eq!(site.grid.get_content(5, 5), TileContent::Dock);
    assert_eq!(game.ledger.transaction_count(), entries);
}

#[test]
fn opening_order_rolls_back_an_unavailable_bay_or_missing_dollar() {
    let mut site = empty_site();
    site.grid.entry_pos = (0, 2);
    site.grid.set_tile_content(1, 2, TileContent::Road);
    site.grid
        .set_tile_content(5, 5, TileContent::ParkingBaySouth);
    site.grid.set_tile_content(5, 6, TileContent::ChargerPad);
    let orders = [
        (BuildTool::Transformer1000kVA, (2, 2)),
        (BuildTool::ChargerDCFC100, (5, 6)),
    ];
    let mut game = GameState::default();
    game.reset_with_cash(139_999.);
    let rev = site.grid.revision;
    let entries = game.ledger.transaction_count();
    assert!(buy_opening(&mut site, &mut game, orders).is_err());
    assert_eq!(site.grid.revision, rev);
    assert_eq!(game.ledger.transaction_count(), entries);
    game.add_charging_revenue(1.);
    let entries = game.ledger.transaction_count();
    assert!(buy_opening(&mut site, &mut game, [orders[0], orders[1], orders[1]]).is_err());
    assert_eq!(site.grid.revision, rev);
    assert!(site.pending_charger_kits.is_empty());
    assert!(site.pending_video_ad_chargers.is_empty());
    assert_eq!(game.ledger.transaction_count(), entries);
    assert_eq!(game.cash, 140_000.);
    buy_opening(&mut site, &mut game, orders).unwrap();
    assert!(site.grid.validate_for_open().can_open);
    assert_eq!(site.pending_charger_kits.len(), 1);
    assert!(site.pending_video_ad_chargers.contains(&(5, 6)));
    assert_eq!(game.cash, 0.);
    assert_eq!(game.ledger.transaction_count(), entries + 1);
    game.ledger.verify_cash(game.cash).unwrap();
}

#[test]
fn a_site_sale_button_pays_once_and_excludes_its_destroyed_transformer() {
    use crate::{
        events::SiteSoldEvent,
        ui::{SellSiteButton, handle_sell_site_clicks},
    };
    let mut app = App::new();
    app.init_resource::<GameState>()
        .add_message::<SiteSoldEvent>()
        .add_systems(Update, handle_sell_site_clicks);
    let mut sites = MultiSiteManager::default();
    let mut first = empty_site();
    let mut second = empty_site();
    second.id = SiteId(2);
    let sold = first.id;
    let remaining = second.id;
    first.total_revenue = 1000.;
    first.grid.place_security_system(1, 1).unwrap();
    first.grid.place_transformer(4, 1, 2500.).unwrap();
    first.grid.place_transformer(7, 1, 100.).unwrap();
    let burned = app
        .world_mut()
        .spawn(Transformer {
            site_id: sold,
            grid_pos: (4, 1),
            rating_kva: 2500.,
            destroyed: true,
            ..default()
        })
        .id();
    first.grid.get_transformer_at_mut(4, 1).unwrap().entity = Some(burned);
    second.grid.place_transformer(7, 1, 2500.).unwrap();
    sites.owned_sites.insert(sold, first);
    sites.owned_sites.insert(remaining, second);
    sites.viewed_site_id = Some(sold);
    app.insert_resource(sites);
    let before = app.world().resource::<GameState>();
    let entries = before.ledger.transaction_count();
    let cash = before.cash;
    for _ in 0..2 {
        app.world_mut().spawn((
            Button,
            Interaction::Pressed,
            SellSiteButton { site_id: sold },
        ));
    }
    app.update();
    let game = app.world().resource::<GameState>();
    assert_eq!(game.cash, cash + 40_000. + 12_500. + 200.);
    assert_eq!(game.ledger.transaction_count(), entries + 1);
    game.ledger.verify_cash(game.cash).unwrap();
    let events = app.world().resource::<Messages<SiteSoldEvent>>();
    assert_eq!(events.len(), 1);
    let sites = app.world().resource::<MultiSiteManager>();
    assert_eq!(sites.viewed_site_id, Some(remaining));
    assert!(sites.get_site(sold).is_none());
    assert_eq!(sites.calculate_site_value(remaining).unwrap(), 87_500.);
}
