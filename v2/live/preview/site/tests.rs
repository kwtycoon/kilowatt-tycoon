//! Exercise the real grid hooks, charger index, dispatch and garage desk.
use super::*;
use bevy::ecs::system::SystemState;
use bevy_northstar::prelude::{AgentPos, Blocking};
use kilowatt_tycoon::{
    components::{ConnectorStandard, Driver, DriverState, MovementPhase, VehicleMovement},
    events::{DriverLeftEvent, EventsPlugin},
    hooks::{ChargerIndex, HooksPlugin},
    systems::{
        self,
        garage::{Action, Circuit, Desk, Location},
    },
};
use kwt_engine::control::OutletControl;
use serde_json::{Value, json};
use std::time::Duration;

fn row(slot: usize) -> Value {
    json!({
        "uid":format!("DC-{slot:02}"), "slot":slot, "status":"CHARGING",
        "capacity":350000, "dc":true, "leads":["SAE_J3400", "IEC_62196_T1_COMBO"],
        "head":0, "kw":85, "kwh":10, "soc":40, "vehicle_type":"crossover",
        "capacity_kwh":80, "target_soc":80, "limit_kw":120
    })
}

fn seed(rows: Value) -> Seed {
    serde_json::from_value(json!({
        "layout":"fleet-depot", "name":"The lot", "hero":"Mallard", "rows":rows
    }))
    .unwrap()
}

fn game(snapshot: Seed) -> App {
    let mut site = SiteState::new(
        SiteId(1),
        snapshot.kind(),
        "Lot".into(),
        3000.,
        1.,
        1,
        (30, 21),
    );
    site.grid = SiteGrid::new(30, 21);
    for i in 0..24 {
        let (x, y) = (2 + (i % 6) * 4, 2 + (i / 6) * 4);
        site.grid
            .set_tile_content(x, y, TileContent::ParkingBaySouth);
        site.grid.set_tile_content(x, y + 1, TileContent::Lot);
    }
    game_on(site, snapshot)
}

fn game_on(mut site: SiteState, snapshot: Seed) -> App {
    let mut app = App::new();
    let mut time = Time::<()>::default();
    time.advance_by(Duration::from_secs_f32(0.1));
    app.add_plugins((HooksPlugin, EventsPlugin))
        .insert_resource(time)
        .init_resource::<ImageAssets>()
        .init_resource::<Assets<Image>>()
        .init_resource::<systems::ChargerSyncRevision>()
        .init_resource::<GameState>()
        .init_resource::<GameClock>()
        .init_resource::<SiteConfig>()
        .init_resource::<PlayerProfile>()
        .init_resource::<EnvironmentState>()
        .init_resource::<TechnicianState>()
        .init_resource::<HeroAssignment>()
        .init_resource::<RepairRequestRegistry>()
        .add_systems(
            Update,
            (
                systems::spawn_missing_site_roots,
                systems::sync_chargers_with_grid,
                sessions::resume.run_if(resource_exists::<Pending>),
                systems::power_dispatch_system,
                systems::charging_system,
            )
                .chain(),
        );
    snapshot.populate(&mut site, &mut app.world_mut().commands());
    app.world_mut().flush();
    let mut sites = MultiSiteManager::default();
    sites.owned_sites.insert(site.id, site);
    sites.switch_to_site(SiteId(1)).unwrap();
    app.insert_resource(sites);
    app.world_mut()
        .resource_mut::<GameClock>()
        .set_speed(GameSpeed::RealTime);
    app.update();
    app
}

#[cfg(not(target_arch = "wasm32"))]
#[test]
fn quick_charge_showcase_delivers_power_on_the_authored_map() {
    let snapshot = quick_charge();
    assert_eq!(snapshot.kind(), SiteArchetype::GasStation);
    let app = game_on(authored(snapshot.kind()), snapshot);
    let site = app
        .world()
        .resource::<MultiSiteManager>()
        .active_site()
        .unwrap();
    assert_eq!(site.grid.get_charger_bays().len(), 8);
    assert!(site.grid_import.vehicle_kw > 0.);
}

#[test]
fn expanded_twenty_cabinet_plaza_has_a_working_main_and_powers_all_visits() {
    let rows: Vec<_> = (1..=20)
        .map(|slot| {
            let mut item = row(slot);
            item["capacity"] = json!(if slot == 1 { 350000 } else { 150000 });
            item["leads"] = json!(["IEC_62196_T1_COMBO", "IEC_62196_T1_COMBO"]);
            item["vehicle_type"] = json!("bus");
            item["capacity_kwh"] = json!(420);
            if slot == 2 {
                item["status"] = json!("AVAILABLE");
            }
            item
        })
        .collect();
    let mut snapshot = seed(json!(rows));
    snapshot.layout = "quick-charge".into();
    let mut app = game_on(authored(snapshot.kind()), snapshot);
    let w = app.world_mut();
    let site = w.resource::<MultiSiteManager>().active_site().unwrap();
    assert_eq!(site.grid.get_charger_bays().len(), 20);
    assert!(
        (site.grid_import.vehicle_kw - 19. * 85.).abs() < 0.1,
        "service {} kVA, bank {} kVA, delivered {} kW",
        site.grid_capacity_kva,
        site.grid.total_transformer_capacity(),
        site.grid_import.vehicle_kw
    );
    assert_eq!(
        w.query::<&Charger>()
            .iter(w)
            .filter(|c| c.current_power_kw > 0.)
            .count(),
        19
    );
}

#[test]
fn seed_resumes_on_the_selected_lead_and_hands_off_to_the_game() {
    let mut input = row(1);
    input["capacity"] = json!(320000);
    let mut app = game(seed(json!([input])));
    let w = app.world_mut();
    assert!(!w.contains_resource::<Pending>());
    let (driver, movement, pos, _) = w
        .query::<(&Driver, &VehicleMovement, &AgentPos, &Blocking)>()
        .single(w)
        .unwrap();
    assert_eq!(movement.phase, MovementPhase::Parked);
    assert_eq!(driver.assigned_bay, Some((pos.0.x as i32, pos.0.y as i32)));
    assert_eq!(driver.vehicle_type, VehicleType::Crossover);
    assert_eq!(driver.battery().target_soc, 0.8);
    assert!((driver.charge_received_kwh - 10. - 85. * 0.1 / 3600.).abs() < 1e-5);
    let id = driver.assigned_charger.unwrap();
    let unit = w.get::<Charger>(id).unwrap();
    assert_eq!(unit.last_head(), 1);
    assert_eq!(
        unit.lead_set().standard(unit.last_head()),
        ConnectorStandard::Nacs
    );
    assert_eq!(unit.name, "DC-01");
    assert_eq!(unit.rated_power_kw, 320.);
    assert_eq!(
        w.resource::<ChargerIndex>().get_by_id(SiteId(1), &unit.id),
        Some(id)
    );
    let control = w.get::<OutletControl>(id).unwrap();
    assert!(!control.supervised);
    assert_eq!(control.ceiling_kw, Some(120.));
    // A subsequent revision must not mistake the nameplate for a rebuild.
    w.resource_mut::<MultiSiteManager>()
        .active_site_mut()
        .unwrap()
        .grid
        .mark_changed();
    w.get_mut::<OutletControl>(id).unwrap().ceiling_kw = Some(40.);
    app.update();
    let w = app.world_mut();
    assert_eq!(w.query::<&Driver>().iter(w).count(), 1);
    assert!((w.get::<Charger>(id).unwrap().current_power_kw - 40.).abs() < 0.01);
    assert_eq!(
        w.resource::<MultiSiteManager>()
            .active_site()
            .unwrap()
            .grid
            .total_transformer_capacity(),
        500.
    );
}

#[test]
fn a_bad_pad_does_not_shift_later_cabinets_or_duplicate_power_stages() {
    let mut idle = row(1);
    idle["status"] = json!("AVAILABLE");
    idle["limit_kw"] = json!(0);
    let mut bad = row(3);
    bad["status"] = json!("OUTOFORDER");
    let mut snapshot = seed(json!([idle, row(2), bad, row(25)]));
    snapshot.pads = vec![(2, 3), (99, 99), (6, 3)];
    snapshot.transformer_kva = Some(1000.);
    let mut app = game(snapshot);
    let w = app.world_mut();
    assert_eq!(w.query::<&Driver>().iter(w).count(), 0);
    assert_eq!(w.query::<&Charger>().iter(w).count(), 2);
    let receipt = &w.resource::<sessions::Receipt>().0;
    assert_eq!(receipt.as_array().unwrap().len(), 2);
    assert_eq!(receipt[0]["slot"], 1);
    assert_eq!(receipt[1]["slot"], 3);
    assert_eq!(receipt[1]["pad"], json!([6, 3]));
    assert_eq!(receipt[1]["vehicle"], Value::Null);
    let index = w.resource::<ChargerIndex>();
    let id = index.get_by_position(SiteId(1), 6, 3).unwrap();
    let unit = w.get::<Charger>(id).unwrap();
    assert_eq!(unit.name, "DC-03");
    assert!(unit.current_fault.is_some() && unit.fault_is_detected);
    let idle = index.get_by_position(SiteId(1), 2, 3).unwrap();
    assert_eq!(w.get::<OutletControl>(idle).unwrap().ceiling_kw, Some(0.));
    assert_eq!(
        w.resource::<MultiSiteManager>()
            .active_site()
            .unwrap()
            .grid
            .total_transformer_capacity(),
        1000.
    );
}

#[test]
fn supplied_faults_use_the_selected_lead_and_normal_repair_states() {
    use kilowatt_tycoon::components::{ConnectorOperation, PlugPhase, SeveredCable};
    let faults = [
        FaultType::CableDamage,
        FaultType::CableTheft,
        FaultType::GroundFault,
        FaultType::CommunicationError,
        FaultType::FirmwareFault,
        FaultType::PaymentError,
        FaultType::StuckConnector,
    ];
    let rows: Vec<_> = faults
        .iter()
        .enumerate()
        .map(|(i, fault)| {
            let mut item = row(i + 1);
            item["status"] = json!("OUTOFORDER");
            item["fault"] = json!(fault);
            item
        })
        .collect();
    let mut app = game(seed(json!(rows)));
    let w = app.world_mut();
    let receipt = &w.resource::<sessions::Receipt>().0;
    assert_eq!(receipt.as_array().unwrap().len(), faults.len());
    for (i, fault) in faults.into_iter().enumerate() {
        let entry = &receipt[i];
        assert_eq!(entry["fault"], json!(fault));
        let id = w
            .resource::<ChargerIndex>()
            .get_by_position(
                SiteId(1),
                entry["pad"][0].as_i64().unwrap() as i32,
                entry["pad"][1].as_i64().unwrap() as i32,
            )
            .unwrap();
        let unit = w.get::<Charger>(id).unwrap();
        assert_eq!(unit.state(), fault.to_charger_state());
        assert!(unit.fault_discovered && unit.fault_is_detected);
        assert_eq!(unit.current_power_kw, 0.);
        assert_eq!(
            w.get::<SeveredCable>(id).is_some(),
            fault == FaultType::CableDamage
        );
        if matches!(fault, FaultType::CableDamage | FaultType::CableTheft) {
            assert_eq!(unit.service_head(), 1);
            assert_eq!(entry["fault_head"], 1);
        }
    }
    let (driver, op) = w
        .query::<(&Driver, &ConnectorOperation)>()
        .single(w)
        .unwrap();
    assert_eq!(driver.state, DriverState::Complete);
    assert_eq!(op.phase, PlugPhase::Stuck);
    let unit = w.get::<Charger>(op.charger).unwrap();
    assert!(unit.connectors.jammed && !unit.is_charging);
    assert_eq!(unit.connectors.engaged, Some(1));
}

#[test]
fn occupied_positions_have_vehicles_without_drawing_power() {
    let mut rows: Vec<_> = (1..=5).map(row).collect();
    for (item, status) in rows.iter_mut().zip(["OCCUPIED", "SUSPENDED", "FINISHED"]) {
        item["status"] = json!(status);
    }
    rows[3]["kw"] = json!(0);
    rows[4]["lead_kw"] = json!(50);
    let mut app = game(seed(json!(rows)));
    let w = app.world_mut();
    assert_eq!(w.query::<&Driver>().iter(w).count(), 5);
    for charger in w.query::<&Charger>().iter(w) {
        let expected = if charger.name == "DC-05" { 50. } else { 0. };
        assert!((charger.current_power_kw - expected).abs() < 0.01);
        assert_eq!(charger.rated_power_kw, 350.);
        assert_eq!(charger.connectors.engaged, Some(1));
    }
    let receipt = &w.resource::<sessions::Receipt>().0;
    for item in receipt.as_array().unwrap() {
        assert_eq!(item["vehicle"], "crossover");
        assert_eq!(item["engaged"], 1);
        assert_eq!(item["leads"], json!(["CCS1", "NACS"]));
    }
}

#[test]
fn imported_depot_main_interrupts_nineteen_visits_and_settles_each_once() {
    use Action::*;
    let mut rows: Vec<_> = (1..=20).map(row).collect();
    rows[1]["status"] = json!("AVAILABLE");
    let mut app = game(seed(json!(rows)));
    let w = app.world_mut();
    assert_eq!(w.query::<&Charger>().iter(w).count(), 20);
    assert_eq!(w.query::<&Driver>().iter(w).count(), 19);
    let free = w
        .query::<(Entity, &Charger)>()
        .iter(w)
        .find(|(_, c)| !c.is_charging)
        .unwrap()
        .0;
    w.resource_mut::<PlayerProfile>().character = Some(CharacterKind::Mallard);
    w.resource_mut::<GameClock>().set_speed(GameSpeed::Service);
    let mut state = SystemState::<(Desk, Commands)>::new(w);
    let (mut desk, mut commands) = state.get_mut(w).unwrap();
    let mut order = desk.start(free, 0, false).unwrap();
    order.work.arrive(Location::Bay);
    for action in [
        Suspend,
        Barriers,
        Go(Location::Panel),
        Directory,
        SelectCircuit(Circuit::Main),
        Switch,
    ] {
        desk.act(&mut order, action, &mut commands, || panic!("no live work"))
            .unwrap();
        order.work.tick(order.work.remaining);
        if let Some(at) = order.work.walking {
            order.work.arrive(at);
        }
    }
    assert_eq!(order.work.interrupted, 19);
    state.apply(w);
    assert!(
        w.query::<&Charger>()
            .iter(w)
            .all(|c| c.isolated && c.current_power_kw == 0.)
    );
    app.update();
    let w = app.world_mut();
    assert!(
        w.query::<&Driver>()
            .iter(w)
            .all(|d| d.state == DriverState::LeftAngry)
    );
    assert_eq!(w.resource::<Messages<DriverLeftEvent>>().len(), 19);
    assert!(w.query::<&Charger>().iter(w).all(|c| !c.is_charging));
    let cash = w.resource::<GameState>().cash;
    app.update();
    assert_eq!(app.world().resource::<GameState>().cash, cash);
}

fn authored(kind: SiteArchetype) -> SiteState {
    use bevy_ecs_tiled::tiled;
    use kilowatt_tycoon::data::{build_site_grid_from_map, extract_template_from_map};
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("assets");
    let map = tiled::Loader::new()
        .load_tmx_map(root.join(kind.map_path()))
        .unwrap();
    let t = extract_template_from_map(&map).unwrap();
    let layout = t.initial_layout.unwrap();
    let mut site = SiteState::new(
        SiteId(1),
        kind,
        t.name,
        t.grid_capacity_kva,
        t.popularity,
        t.challenge_level,
        t.grid_size.into(),
    );
    site.grid = build_site_grid_from_map(&map, layout.entry_pos.unwrap(), layout.exit_pos.unwrap());
    site
}

#[test]
fn explore_all_samples_and_adaptive_layouts_keep_every_charger_reachable() {
    use bevy_northstar::prelude::*;
    let cell = |(x, y): Cell| UVec3::new(x as u32, y as u32, 0);
    assert_eq!(catalog().len(), SiteArchetype::all_variants().len());
    for kind in SiteArchetype::all_variants() {
        assert_eq!(
            catalog().iter().filter(|entry| entry.map == *kind).count(),
            1,
            "{kind:?}"
        );
    }
    for layout in catalog() {
        let original = authored(layout.map);
        let mut counts = vec![layout.sample];
        if layout.adaptive {
            counts.extend([1, 2, 4, 5, 9, 24, 26, 32, 33]);
        }
        for n in counts {
            let seed = layout.example(n);
            let mut site = original.clone();
            let mut world = World::new();
            seed.populate(&mut site, &mut world.commands());
            world.flush();
            let grid = &site.grid;
            let label = format!("{} x {n}", layout.id);
            assert_eq!(grid.get_charger_bays().len(), n, "{label}");
            assert!(grid.validate_for_open().can_open, "{label}");
            let nav = create_northstar_grid(grid);
            let pending = world.resource::<Pending>();
            assert_eq!(pending.cabinets.len(), n, "{label}");
            for (pos, row) in &pending.cabinets {
                let vehicle = row.vehicle(&site, pos.bay);
                let point = cell(pos.bay);
                for (start, end) in [
                    (cell(grid.vehicle_entry(vehicle)), point),
                    (point, cell(grid.vehicle_exit(vehicle))),
                ] {
                    let path = nav
                        .pathfind(&mut PathfindArgs::new(start, end))
                        .unwrap_or_else(|| panic!("{label}: no path {start:?} -> {end:?}"));
                    assert_eq!(path.path().last(), Some(&end), "{label}");
                }
            }
            // A smaller practice shift uses a prefix of the campaign bays.
            // A larger import may extend the street but must keep those anchors.
            let before = seed.positions(&original.grid);
            let after = seed.positions(grid);
            for (a, b) in before.iter().zip(&after) {
                let (a, b) = (a.unwrap(), b.unwrap());
                assert_eq!((a.bay, a.pad), (b.bay, b.pad), "{label}");
            }
        }
    }
}
