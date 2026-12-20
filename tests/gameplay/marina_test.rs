//! Headless coverage of the authored Breakwater Marina, including both
//! disjoint traffic networks sharing power, charger queues and a ledger.
use bevy::prelude::*;
use bevy_ecs_tiled::tiled;
use bevy_northstar::prelude::{AgentPos, CardinalNeighborhood, NorthstarPlugin, PathingSet};
use kilowatt_tycoon::components::{
    Charger, Driver, DriverState, MovementPhase, PatienceLevel, VehicleFootprint, VehicleMovement,
    VehicleType::{self, CamperVan, Speedboat},
};
use kilowatt_tycoon::data::tiled_loader::{
    build_site_grid_from_map, extract_template_from_map, parse_archetype, parse_tile_content,
    tile_id_to_content,
};
use kilowatt_tycoon::events::{
    ChargerFaultEvent, ChargingCompleteEvent, DriverArrivedEvent, DriverLeftEvent,
};
use kilowatt_tycoon::hooks::HooksPlugin;
use kilowatt_tycoon::resources::{
    BuildState, ChargerPadType, DriverData, EnvironmentState, GameClock, GameState, ImageAssets,
    MultiSiteManager, PlayerProfile, SellResult, SiteArchetype, SiteConfig, SiteGrid, SiteId,
    SiteState, TechnicianState, TileContent, create_northstar_grid,
};
use kilowatt_tycoon::systems::{
    ChargerSyncRevision, charger_cooldown_system, charger_state_system, charging_system,
    driver_arrival_system, driver_spawn_system, northstar_arrival_detection,
    northstar_cleanup_exited, northstar_clear_cooldown_on_success,
    northstar_handle_pathfinding_failed, northstar_handle_reroute_failed, northstar_move_vehicles,
    northstar_trigger_departure, patience_system, power_dispatch_system, queue_assignment_system,
    sync_chargers_with_grid, time_system, vehicle_lane_preferences,
};
use std::collections::{HashMap, HashSet};
use std::time::Duration;

type Cell = (i32, i32);

fn map() -> tiled::Map {
    tiled::Loader::new()
        .load_tmx_map(
            std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("assets/maps/05_breakwater_marina.tmx"),
        )
        .unwrap()
}

fn marina() -> SiteState {
    let map = map();
    let template = extract_template_from_map(&map).unwrap();
    let layout = template.initial_layout.unwrap();
    let mut site = SiteState::new(
        SiteId(1),
        parse_archetype(&template.archetype).unwrap(),
        template.name,
        template.grid_capacity_kva,
        template.popularity,
        template.challenge_level,
        template.grid_size.into(),
    );
    site.grid = build_site_grid_from_map(&map, layout.entry_pos.unwrap(), layout.exit_pos.unwrap());
    site
}

#[test]
fn marina_template_and_tileset_agree_with_the_playable_grid() {
    let site = marina();
    assert_eq!(site.name, "Breakwater Marina");
    assert_eq!(site.archetype, SiteArchetype::Marina);
    assert!(SiteArchetype::all_variants().contains(&site.archetype));
    let map = map();
    let template = extract_template_from_map(&map).unwrap();
    for id in 178..=182 {
        let def = map.tilesets()[0].get_tile(id).unwrap();
        let image = def.image.as_ref().unwrap();
        assert!(image.source.is_file(), "{:?}", image.source);
        assert_eq!((image.width, image.height), (64, 64));
        let name = def.user_type.as_str();
        let content = tile_id_to_content(id);
        assert_eq!(parse_tile_content(name), content, "{name}");
        assert!(
            template
                .initial_layout
                .as_ref()
                .unwrap()
                .locked_tiles
                .iter()
                .any(|t| {
                    let [x, y] = t.pos;
                    t.content == *name
                        && site.grid.get_content(x, y) == content
                        && site.grid.is_tile_locked(x, y)
                }),
            "missing {name} in the locked layout"
        );
    }
}

// Flood only through ordinary drive cells. A bay must still be reachable
// when every other bay is occupied. Crossing the dock must be impossible.
fn reachable(grid: &SiteGrid, origin: Cell) -> HashSet<Cell> {
    let mut seen = HashSet::from([origin]);
    let mut pending = vec![origin];
    while let Some((x, y)) = pending.pop() {
        for p in [(x - 1, y), (x + 1, y), (x, y - 1), (x, y + 1)] {
            if grid.get_content(p.0, p.1).is_driveable() && seen.insert(p) {
                pending.push(p);
            }
        }
    }
    seen
}

#[test]
fn road_and_fairway_have_separate_gates_queues_and_full_length_approaches() {
    use TileContent::*;
    let grid = marina().grid;
    let road = reachable(&grid, grid.vehicle_entry(CamperVan));
    let water = reachable(&grid, grid.vehicle_entry(Speedboat));
    assert!(road.is_disjoint(&water));
    assert!(
        water
            .iter()
            .all(|&(x, y)| grid.get_content(x, y) == Fairway)
    );
    assert_eq!(grid.get_parking_bays().len(), 12);
    for (kind, route, row, waiting) in [(Speedboat, &water, 19, 1), (CamperVan, &road, 2, 2)] {
        assert_eq!(grid.vehicle_entry(kind), (0, row));
        assert_eq!(grid.vehicle_exit(kind), (grid.width - 1, row));
        assert!(route.contains(&grid.vehicle_exit(kind)));
        let bays: Vec<_> = grid
            .get_parking_bays()
            .into_iter()
            .filter(|&(x, y)| grid.get_content(x, y).accepts_vehicle(kind))
            .collect();
        assert_eq!(bays.len(), 6);
        let mut occupied = Vec::new();
        for _ in 0..waiting {
            let tile = grid.find_waiting_tile(&occupied, &[], &bays).unwrap();
            assert!(route.contains(&tile));
            occupied.push(tile);
        }
        assert_eq!(grid.find_waiting_tile(&occupied, &[], &bays), None);
        for (x, y) in bays {
            assert_eq!(kind.footprint_length_tiles(), 2);
            assert!(!grid.get_content(x, y).accepts_vehicle(VehicleType::Sedan));
            if kind == Speedboat {
                assert!(water.contains(&(x, y + 1)) && water.contains(&(x, y + 2)));
                assert_eq!(grid.get_content(x - 1, y - 1), Dock);
                assert_eq!(grid.get_content(x - 1, y), OpenWater);
                assert_eq!(grid.get_content(x - 1, y + 1), OpenWater);
            } else {
                for dy in [-2, -1, 1, 2] {
                    assert!(
                        road.contains(&(x, y + dy)),
                        "obstructed pull-through at ({x},{y})"
                    );
                }
            }
        }
    }
}

#[test]
fn every_model_installs_sells_and_rebuilds_on_both_sides() {
    use ChargerPadType::*;
    let mut grid = marina().grid;
    let bays = grid.get_parking_bays();
    assert!(!grid.validate_for_open().can_open);
    for model in [L2, DCFC50, DCFC100, DCFC150, DCFC350] {
        for sell_by_pad in [false, true] {
            let mut sales = vec![];
            for &(x, y) in &bays {
                let bay = grid.get_content(x, y);
                let pad = if bay == TileContent::BoatSlip {
                    (x, y - 1)
                } else {
                    (x - 1, y)
                };
                assert_eq!(grid.get_content(pad.0, pad.1), TileContent::ChargerPad);
                assert_eq!(grid.charger_bay_for_pad(pad.0, pad.1), Some((x, y)));
                let locked = grid.is_tile_locked(pad.0, pad.1);
                grid.place_charger(x, y, model).unwrap();
                assert_eq!(grid.charger_bay_for_pad(pad.0, pad.1), None);
                assert_eq!(
                    grid.get_tile(pad.0, pad.1).unwrap().linked_parking_bay,
                    Some((x, y))
                );
                assert!(grid.place_charger(x, y, model).is_err());
                sales.push(((x, y), bay, pad, locked));
            }
            assert_eq!(grid.get_charger_bays().len(), 12);
            assert_eq!(grid.validate_for_open().can_open, !model.is_dcfc());
            for (pos, bay, pad, locked) in sales {
                let (x, y) = if sell_by_pad { pad } else { pos };
                assert_eq!(grid.sell(x, y), Ok(SellResult::SoldCharger(model)));
                let revision = grid.revision;
                assert!(grid.sell(pad.0, pad.1).is_err());
                assert_eq!(grid.revision, revision);
                assert_eq!(grid.get_content(pos.0, pos.1), bay);
                let tile = grid.get_tile(pad.0, pad.1).unwrap();
                assert_eq!(tile.content, TileContent::ChargerPad);
                assert_eq!(tile.is_locked, locked);
                assert!(tile.charger_type.is_none() && tile.linked_parking_bay.is_none());
                assert_eq!(grid.charger_bay_for_pad(pad.0, pad.1), Some(pos));
            }
            assert!(grid.get_charger_bays().is_empty());
        }
    }
}

fn visit(id: &str, vehicle: VehicleType, kwh: f32) -> DriverData {
    DriverData {
        max_charge_kw: None,
        arrival_soc: None,
        inlet: None,
        id: id.into(),
        vehicle,
        charge_needed_kwh: kwh,
        arrival_time: 0.,
        evcc_id: None,
        target_charger: None,
        vehicle_name: vehicle.sprite_name().into(),
        patience: PatienceLevel::High,
        notes: String::new(),
    }
}

#[derive(Clone, Copy)]
enum Scenario {
    BothQueues,
    FarEnd,
    SlipHandoff,
}

fn station(scenario: Scenario) -> App {
    use ChargerPadType::*;
    let mut app = App::new();
    let mut site = marina();
    site.grid.place_transformer(1, 9, 500.).unwrap();
    site.root_entity = Some(app.world_mut().spawn_empty().id());
    site.service_strategy.pricing.flat.price_kwh = 0.50;
    site.demand_state.enabled = false;
    site.driver_schedule.drivers = vec![
        visit("boat-1", Speedboat, 64.),
        visit("van-1", CamperVan, 18.),
    ];
    if matches!(scenario, Scenario::BothQueues) {
        // Reproduce an inbound boat meeting a reversing boat at (4,19).
        // Both second arrivals must wait for bays on their own networks.
        site.grid.place_charger(4, 14, DCFC50).unwrap();
        site.grid.place_charger(6, 8, L2).unwrap();
        site.driver_schedule.drivers.extend([
            visit("boat-2", Speedboat, 32.),
            visit("van-2", CamperVan, 10.),
        ]);
    } else if matches!(scenario, Scenario::SlipHandoff) {
        // End payment and begin reversing with no other customers. Only
        // then send a new skipper, just as a newly free plug is advertised.
        site.grid.place_charger(4, 14, DCFC50).unwrap();
        site.driver_schedule.drivers[1] = DriverData {
            inlet: None,
            arrival_time: f32::MAX,
            ..visit("boat-2", Speedboat, 32.)
        };
        app.add_systems(
            First,
            |q: Query<&Driver>, mut sites: ResMut<MultiSiteManager>| {
                if q.iter()
                    .any(|d| d.id == "boat-1" && d.state == DriverState::Leaving)
                {
                    sites.active_site_mut().unwrap().driver_schedule.drivers[1].arrival_time = 0.;
                }
            },
        );
    } else {
        // Check the far end of both rows and reverse the connector types.
        site.grid.place_charger(19, 14, L2).unwrap();
        site.grid.place_charger(21, 8, DCFC150).unwrap();
    }
    assert!(site.grid.validate_for_open().can_open);
    let grid = create_northstar_grid(&site.grid);
    let id = site.id;
    let mut sites = MultiSiteManager::default();
    sites.owned_sites.insert(id, site);
    sites.switch_to_site(id).unwrap();
    let mut time = Time::<()>::default();
    time.advance_by(Duration::from_secs_f64(1. / 30.));
    // Use the normal movement, allocation, payment and cleanup systems.
    // Disable impatience only in the forced queue regression.
    app.add_plugins((
        HooksPlugin,
        NorthstarPlugin::<CardinalNeighborhood>::default(),
    ))
    .insert_resource(time)
    .insert_resource(sites)
    .init_resource::<SiteConfig>()
    .init_resource::<GameState>()
    .init_resource::<GameClock>()
    .init_resource::<BuildState>()
    .init_resource::<EnvironmentState>()
    .init_resource::<PlayerProfile>()
    .init_resource::<TechnicianState>()
    .init_resource::<ChargerSyncRevision>()
    .init_resource::<Assets<Image>>()
    .init_resource::<ImageAssets>()
    .add_message::<DriverArrivedEvent>()
    .add_message::<ChargerFaultEvent>()
    .add_message::<ChargingCompleteEvent>()
    .add_message::<DriverLeftEvent>()
    .add_systems(
        Startup,
        (
            sync_chargers_with_grid,
            |mut chargers: Query<&mut Charger>| {
                for mut charger in &mut chargers {
                    charger.connector_jam_chance = 0.;
                }
            },
        )
            .chain(),
    )
    .add_systems(
        Update,
        (
            time_system,
            driver_spawn_system,
            driver_arrival_system,
            vehicle_lane_preferences,
        )
            .chain()
            .before(PathingSet),
    )
    .add_systems(
        Update,
        (
            charger_state_system,
            charger_cooldown_system,
            power_dispatch_system,
            charging_system,
            queue_assignment_system,
            patience_system.run_if(move || !matches!(scenario, Scenario::BothQueues)),
            northstar_move_vehicles,
            northstar_arrival_detection,
            northstar_trigger_departure,
            northstar_handle_pathfinding_failed,
            northstar_handle_reroute_failed,
            northstar_clear_cooldown_on_success,
        )
            .chain()
            .after(PathingSet),
    )
    // Let the test observe the actual exit before despawning.
    .add_systems(First, northstar_cleanup_exited);
    app.world_mut().resource_mut::<BuildState>().is_open = true;
    app.world_mut().spawn(grid);
    app
}

#[test]
fn both_queues_advance_charge_pay_and_clear_their_own_exit() {
    check_routes(station(Scenario::BothQueues), &["boat-2", "van-2"]);
}

#[test]
fn ordinary_sessions_with_patience_reach_the_far_slip_and_pull_through() {
    check_routes(station(Scenario::FarEnd), &[]);
}

#[test]
fn patient_skipper_waits_for_a_departing_boat_then_uses_the_same_berth() {
    check_routes(station(Scenario::SlipHandoff), &["boat-2"]);
}

fn check_routes(mut app: App, expected_queue: &[&str]) {
    let schedule = &app
        .world()
        .resource::<MultiSiteManager>()
        .active_site()
        .unwrap()
        .driver_schedule
        .drivers;
    let visits = schedule.len();
    let kwh: f32 = schedule.iter().map(|d| d.charge_needed_kwh).sum();
    let revenue = kwh * 0.50;
    let opening = app.world().resource::<GameState>().cash;
    let mut drivers = app
        .world_mut()
        .query::<(&Driver, &VehicleMovement, &VehicleFootprint, &AgentPos)>();
    let mut traces = HashMap::<String, Vec<Cell>>::new();
    let mut queued = HashSet::new();
    let mut paid = HashSet::new();
    let mut exited = HashSet::new();
    for _ in 0..1500 {
        app.update();
        let world = app.world();
        let site = world.resource::<MultiSiteManager>().active_site().unwrap();
        let grid = &site.grid;
        let mut berth = None;
        for (d, m, f, p) in drivers.iter(world) {
            let (x, y) = (p.0.x as i32, p.0.y as i32);
            let kind = d.vehicle_type;
            let route = traces.entry(d.id.clone()).or_default();
            assert_eq!(f.length_tiles, 2);
            if let Some(&(a, b)) = route.last() {
                assert!(
                    (a - x).abs() + (b - y).abs() <= 1,
                    "{} skipped a cell",
                    d.id
                );
            } else {
                assert_eq!((x, y), grid.vehicle_entry(kind));
            }
            if route.last() != Some(&(x, y)) {
                route.push((x, y));
            }
            let cell = grid.get_content(x, y);
            assert!(cell.is_driveable() || cell.accepts_vehicle(kind));
            assert_eq!(
                matches!(cell, TileContent::Fairway | TileContent::BoatSlip),
                kind == Speedboat
            );
            if let Some((bx, by)) = d.assigned_bay {
                assert!(grid.get_content(bx, by).accepts_vehicle(kind));
                if kind == Speedboat {
                    // These runs install a single unit on the quay. Its
                    // reservation must survive until the boat backs clear.
                    assert_eq!(berth.replace((bx, by)), None, "two boats assigned");
                }
            }
            if d.state == DriverState::Queued {
                assert_eq!(d.waiting_tile, Some((x, y)));
                assert!(grid.waiting_spaces.contains(&(x, y)));
                queued.insert(d.id.clone());
            }
            if d.state == DriverState::Charging {
                assert!(cell.accepts_vehicle(kind));
                let unit = world.get::<Charger>(d.assigned_charger.unwrap()).unwrap();
                assert_eq!(
                    grid.get_tile(x, y).unwrap().linked_charger_pad,
                    unit.grid_position
                );
            }
            if m.phase == MovementPhase::Exited {
                assert_eq!((x, y), grid.vehicle_exit(kind));
                assert_eq!(d.charge_received_kwh, d.charge_needed_kwh);
                let lead = route
                    .iter()
                    .position(|&(a, b)| grid.get_content(a, b).is_parking())
                    .unwrap();
                let (a, b) = route[lead];
                let dy = if kind == Speedboat { 1 } else { -1 };
                // The bow goes back out over its approach, while a van
                // clears its full length before turning out of the bay.
                assert_eq!(route[lead - 2..lead], [(a, b + 2 * dy), (a, b + dy)]);
                assert_eq!(route[lead + 1..lead + 3], [(a, b + 1), (a, b + 2)]);
                exited.insert(d.id.clone());
            }
        }
        for payment in world
            .resource::<Messages<ChargingCompleteEvent>>()
            .iter_current_update_messages()
        {
            assert!(paid.insert(payment.driver_entity));
            assert_eq!(payment.revenue, payment.energy_delivered * 0.50);
        }
        if exited.len() == visits && drivers.iter(world).next().is_none() {
            break;
        }
    }
    assert_eq!(exited.len(), visits, "unfinished routes: {traces:?}");
    assert_eq!(
        queued,
        expected_queue.iter().map(|s| s.to_string()).collect()
    );
    assert_eq!(paid.len(), visits);
    let mut chargers = app.world_mut().query::<&Charger>();
    let world = app.world();
    assert!(drivers.iter(world).next().is_none());
    let site = world.resource::<MultiSiteManager>().active_site().unwrap();
    for unit in chargers.iter(world) {
        let (x, y) = unit.grid_position.unwrap();
        let (bx, by) = site
            .grid
            .get_tile(x, y)
            .unwrap()
            .linked_parking_bay
            .unwrap();
        let afloat = site.grid.get_content(bx, by) == TileContent::BoatSlip;
        for head in unit.connectors.heads {
            assert_eq!(
                head.flex > 0.,
                afloat && head.cycles > 0,
                "lead at {x},{y} {head:?}"
            );
        }
    }
    assert_eq!(site.charger_queue.total_waiting(), 0);
    assert_eq!(site.sessions_today, visits as i32);
    assert_eq!(site.energy_delivered_kwh_today, kwh);
    assert_eq!(site.total_revenue, revenue);
    let game = world.resource::<GameState>();
    assert_eq!(
        (game.sessions_completed, game.sessions_failed),
        (visits as i32, 0)
    );
    assert_eq!(game.cash, opening + revenue);
    assert_eq!(game.ledger.gross_revenue_f32(), revenue);
    game.ledger.verify_cash(game.cash).unwrap();
    assert!(game.ledger.is_balanced());
}
