//! Use two independent Bevy worlds and actual TMX layouts. Keeping the first
//! one running cannot accidentally make the second one pass.
use super::*;
use crate::audio::SoundEnabled;
use crate::ui::input::Interaction;
use crate::{
    components::{Charger, FaultType, Transformer},
    events::{ChargerFaultResolvedEvent, RepairCompleteEvent},
    hooks::{ChargerIndex, HooksPlugin},
    systems::{
        self,
        garage::{Action, Assembly, Circuit, Desk, Location, Order},
        northstar_movement::queue_test::load_site,
    },
};
use bevy::ecs::system::{RunSystemOnce, SystemState};
use std::path::PathBuf;
mod recovery;
mod shifts;

struct TestFolder(PathBuf);

impl TestFolder {
    fn new() -> Self {
        let path = std::env::temp_dir().join(format!("kwt-save-{:016x}", rand::random::<u64>()));
        std::fs::create_dir(&path).unwrap();
        Self(path)
    }

    fn device(&self) -> Device {
        Device::Folder(self.0.clone())
    }
}

impl Drop for TestFolder {
    fn drop(&mut self) {
        std::fs::remove_dir_all(&self.0).unwrap();
    }
}

fn boot(folder: &TestFolder, launch: Launch) -> App {
    boot_in_view(folder, launch, false)
}

fn boot_in_view(folder: &TestFolder, launch: Launch, garage: bool) -> App {
    let mut app = App::new();
    app.add_plugins(HooksPlugin)
        .insert_resource(Files::new(folder.device()))
        .insert_resource(SoundEnabled(false))
        .init_resource::<GameState>()
        .init_resource::<GameClock>()
        .init_resource::<PlayerProfile>()
        .init_resource::<MultiSiteManager>()
        .init_resource::<BuildState>()
        .init_resource::<BuildWatch>()
        .init_resource::<TutorialState>()
        .init_resource::<TicketCounter>()
        .init_resource::<RepairRequestRegistry>()
        .init_resource::<TechnicianState>()
        .init_resource::<HeroAssignment>()
        .init_resource::<AchievementState>()
        .init_resource::<ReturnVisits>()
        .init_resource::<FleetContractManager>()
        .init_resource::<Weekly>()
        .init_resource::<EnvironmentState>()
        .init_resource::<CarbonCreditMarket>()
        .init_resource::<UnitSystem>()
        .init_resource::<ImageAssets>()
        .init_resource::<Assets<Image>>()
        .init_resource::<systems::ChargerSyncRevision>()
        .init_resource::<systems::TransformerSyncRevision>()
        .init_resource::<Time>()
        .insert_resource(State::new(AppState::Playing))
        .init_resource::<NextState<AppState>>()
        .insert_resource(launch);
    if garage {
        app.init_resource::<MorningWork>()
            .add_message::<RepairCompleteEvent>()
            .add_message::<ChargerFaultResolvedEvent>()
            .add_message::<SaveAction>();
    }
    lifecycle::launch(app.world_mut());
    app
}

fn add_sites(world: &mut World, kinds: &[SiteArchetype]) {
    let mut profile = PlayerProfile::with_name("Volt & Fils ⚡");
    profile.character = Some(CharacterKind::Raccoon);
    world.insert_resource(profile);
    world.resource_mut::<TutorialState>().skip();
    world
        .resource_mut::<GameState>()
        .add_charging_revenue(193.37);
    world
        .resource_mut::<AchievementState>()
        .unlock(AchievementKind::PlugAndPlay);
    for &kind in kinds {
        let mut site = load_site(kind);
        let listing = SiteListingInfo {
            name: site.name.clone(),
            description: String::new(),
            archetype: kind,
            grid_capacity_kva: site.grid_capacity_kva,
            popularity: site.popularity,
            challenge_level: site.challenge_level,
            rent_cost: 0.,
            grid_size: (site.grid.width, site.grid.height),
        };
        let id = world
            .resource_mut::<MultiSiteManager>()
            .rent_site(&listing, &default(), &default(), &GameDataAssets::default())
            .unwrap();
        site.id = id;
        let model = if matches!(kind, SiteArchetype::ScooterHub | SiteArchetype::Curbside) {
            ChargerPadType::L2
        } else {
            ChargerPadType::DCFC150
        };
        assert!(
            site.grid
                .get_parking_bays()
                .into_iter()
                .any(|(x, y)| site.grid.place_charger(x, y, model).is_ok())
        );
        site.bess_state.add_capacity(300., 100.);
        site.bess_state.soc_kwh = 129.;
        site.solar_state.add_capacity(48.);
        site.site_upgrades.has_marketing = true;
        site.service_strategy.pricing.flat.price_kwh = 0.61;
        world
            .resource_mut::<MultiSiteManager>()
            .owned_sites
            .insert(id, site);
        world
            .resource_mut::<MultiSiteManager>()
            .switch_to_site(id)
            .unwrap();
        world
            .run_system_once(systems::spawn_missing_site_roots)
            .unwrap();
        world
            .run_system_once(systems::sync_chargers_with_grid)
            .unwrap();
        world
            .run_system_once(systems::sync_transformers_with_grid)
            .unwrap();
        let e = charger(world, id);
        let mut c = world.get_mut::<Charger>(e).unwrap();
        c.connectors.heads[0].cycles = 10 + id.0;
        c.connectors.heads[0].flex = 0.42;
        c.anti_theft_cable = true;
    }
}

fn charger(world: &World, site: SiteId) -> Entity {
    world
        .resource::<ChargerIndex>()
        .get_by_id(site, "chg_01")
        .unwrap()
}

fn restore(world: &mut World) {
    assert!(!world.resource::<CompanySaves>().show_continue);
    assert_eq!(world.resource::<CompanySaves>().status, SaveStatus::Saved);
    world
        .run_system_once(systems::spawn_missing_site_roots)
        .unwrap();
    world.run_system_once(restore_equipment).unwrap();
    // A second visit to Playing, e.g. on resume, must not duplicate any equipment.
    world.run_system_once(restore_equipment).unwrap();
    world
        .run_system_once(systems::sync_chargers_with_grid)
        .unwrap();
    world
        .run_system_once(systems::sync_transformers_with_grid)
        .unwrap();
}

fn open_work_order(world: &mut World) -> Order {
    world.init_resource::<Messages<RepairCompleteEvent>>();
    world.init_resource::<Messages<ChargerFaultResolvedEvent>>();
    let id = charger(world, SiteId(1));
    let mut state = SystemState::<Desk>::new(world);
    let mut desk = state.get_mut(world).unwrap();
    let mut order = desk.start(id, 0, false).unwrap();
    let pad = desk.units.get(id).unwrap().1.grid_position.unwrap();
    desk.sites.active_site_mut().unwrap().parts_cart.stop = CartStop::Bay(pad);
    desk.clock.set_speed(GameSpeed::Service);
    order.work.arrive(Location::Bay);
    order
}

#[test]
fn garage_practice_cannot_load_retry_or_replace_the_company() {
    let folder = TestFolder::new();
    let mut app = boot_in_view(&folder, Launch::New, true);
    add_sites(app.world_mut(), &[SiteArchetype::ParkingLot]);
    watch_build(app.world_mut());
    let slot = folder.0.join("kwtycoon.company.a");
    let paid = std::fs::read(&slot).unwrap();

    temporary_company(&mut app);
    let world = app.world_mut();
    world.insert_resource(Launch::Home);
    lifecycle::launch(world);
    let saves = world.resource::<CompanySaves>();
    assert_eq!(saves.status, SaveStatus::Disabled);
    assert!(saves.summary.is_none() && !saves.show_continue && !saves.can_retry_service());
    let files = world.resource::<Files>();
    assert_eq!(files.company.revision(), None);
    assert_eq!(files.weekly.revision(), None);

    world.resource_mut::<GameState>().add_charging_revenue(53.);
    watch_build(world);
    assert!(!checkpoint(world, false, true));
    assert_eq!(std::fs::read(slot).unwrap(), paid);
    assert!(!folder.0.join("kwtycoon.company.b").exists());
}

#[test]
fn a_configured_rebuild_is_paid_once_on_either_side_of_entity_sync() {
    use crate::systems::garage::Wiring::*;
    check_rebuild(BuildTool::ChargerDCFC150, Original, 80_170., "CCS1", true);
    check_rebuild(BuildTool::ChargerMCS1000, Original, 300_085., "MCS", false);
    check_rebuild(BuildTool::ChargerDCFC150, Mixed, 80_920., "CCS1", true);
    check_rebuild(BuildTool::ChargerDCFC150, Nacs, 81_670., "NACS", true);
    check_rebuild(BuildTool::ChargerDCFC100, Nacs, 60_835., "NACS", false);
    check_rebuild(BuildTool::ChargerL2, Nacs, 3_210., "NACS", false);
}

fn check_rebuild(
    tool: BuildTool,
    wiring: crate::systems::garage::Wiring,
    price: f32,
    standard: &str,
    dual: bool,
) {
    use crate::systems::{build_input::try_place_tile, garage::Kit};
    let folder = TestFolder::new();
    let mut app = boot_in_view(&folder, Launch::New, true);
    let w = app.world_mut();
    add_sites(w, &[SiteArchetype::ParkingLot]);
    let old = charger(w, SiteId(1));
    let (x, y) = w.get::<Charger>(old).unwrap().grid_position.unwrap();
    let mut placement = SystemState::<(
        ResMut<GameState>,
        ResMut<MultiSiteManager>,
        Query<&Transformer>,
    )>::new(w);
    let (mut game, mut manager, transformers) = placement.get_mut(w).unwrap();
    let site = manager.active_site_mut().unwrap();
    let mut build = BuildState {
        selected_tool: BuildTool::Sell,
        ..default()
    };
    try_place_tile(
        &mut build,
        &mut game,
        site,
        Kit::default(),
        &transformers,
        x,
        y,
    );
    let balance = game.cash;
    let count = game.ledger.transaction_count();
    build.selected_tool = tool;
    let kit = Kit {
        wiring,
        finish: 1,
        swivel: true,
    };
    try_place_tile(&mut build, &mut game, site, kit, &transformers, x, y);
    assert_eq!(game.cash, balance - price);
    assert_eq!(site.pending_charger_kits.len(), 1);
    let mut duplicate = Company::capture(w, false);
    assert!(duplicate.valid() && duplicate.equipment.chargers.is_empty());
    duplicate
        .equipment
        .chargers
        .push((SiteId(1), w.get::<Charger>(old).unwrap().clone()));
    assert!(
        !duplicate.valid(),
        "one owner per pad, including pending kits"
    );

    // The toolkit can change independently while the paid cabinet waits.
    w.insert_resource(Kit {
        wiring: Default::default(),
        finish: 2,
        swivel: false,
    });
    let verify = |world: &mut World| {
        world
            .run_system_once(systems::sync_chargers_with_grid)
            .unwrap();
        let mut chargers = world.query::<&Charger>();
        let c = chargers.single(world).unwrap();
        assert_eq!(c.connectors.finish, 1);
        assert_eq!(c.connectors.reinforced_guide, [true, dual]);
        assert_eq!(c.lead_count(), 1 + usize::from(dual));
        assert_eq!(c.connector_name(), standard);
        assert_eq!(
            c.lead_set(),
            wiring.configure(tool.charger_model().unwrap()).lead_set()
        );
        assert_eq!(c.connectors.heads[0].cycles, 0);
        assert!(
            world
                .resource::<MultiSiteManager>()
                .active_site()
                .unwrap()
                .pending_charger_kits
                .is_empty()
        );
        let game = world.resource::<GameState>();
        assert_eq!(game.cash, balance - price);
        assert_eq!(game.ledger.transaction_count(), count + 1);
    };
    for _ in 0..2 {
        assert!(checkpoint(w, false, false));
        let mut cold = boot(&folder, Launch::Continue);
        restore(cold.world_mut());
        verify(cold.world_mut());
        verify(w);
        assert!(w.get::<Charger>(old).is_none());
    }
    let (mut game, mut manager, transformers) = placement.get_mut(w).unwrap();
    let site = manager.active_site_mut().unwrap();
    build.selected_tool = BuildTool::Sell;
    try_place_tile(
        &mut build,
        &mut game,
        site,
        Kit::default(),
        &transformers,
        x,
        y,
    );
    assert_eq!(
        game.cash,
        balance - price + GameState::build_refund(tool.cost()) as f32
    );
}

fn perform(world: &mut World, order: &mut Order, steps: &[Action], roll: f32) {
    let mut system = SystemState::<(Desk, Commands)>::new(world);
    for &action in steps {
        let (mut desk, mut commands) = system.get_mut(world).unwrap();
        desk.act(order, action, &mut commands, || roll).unwrap();
        order.work.tick(order.work.remaining);
        if let Some(to) = order.work.walking {
            order.work.arrive(to);
        }
        system.apply(world);
    }
}

#[test]
fn a_closed_lot_saves_the_returned_assembly_and_fees_only_after_handback() {
    use Action::{
        ContinueLive, Door, Finish, Fit, Guide, HandBack, LoadTest, Remove, Retainer, Select,
        Shield, Startup, Upgrade,
    };
    let folder = TestFolder::new();
    let mut app = boot(&folder, Launch::New);
    app.add_message::<SaveAction>();
    let w = app.world_mut();
    add_sites(w, &[SiteArchetype::ParkingLot]);
    watch_build(w);
    let balance = w.resource::<GameState>().cash;
    let mut job = open_work_order(w);
    perform(
        w,
        &mut job,
        &[
            Select(1),
            Finish(2),
            Upgrade,
            Door,
            ContinueLive,
            Shield,
            Guide,
            Retainer,
            Remove,
            Fit,
        ],
        0.99,
    );
    assert_eq!(job.work.quote.target, 1);
    let price = job.work.quote.connector + systems::garage::GUIDE_PRICE + 40.;
    assert_eq!(w.resource::<GameState>().cash, balance - price);
    assert_eq!(w.resource::<GameClock>().game_time, 0.);
    watch_build(w);
    assert!(!checkpoint(w, false, true));
    checkpoint_day_end(w);
    // A speed change alone may not turn a disassembled machine into a save.
    w.resource_mut::<GameClock>().set_speed(GameSpeed::Fast);
    assert!(!checkpoint(w, false, false));
    w.resource_mut::<GameClock>().set_speed(GameSpeed::Service);
    for request in [
        SaveAction::Save,
        SaveAction::Menu,
        SaveAction::New,
        SaveAction::Discard,
        SaveAction::Continue,
        SaveAction::RetryService,
    ] {
        w.write_message(request);
        actions(w);
        assert!(matches!(
            w.resource::<NextState<AppState>>(),
            NextState::Unchanged
        ));
    }
    assert!(!folder.0.join("kwtycoon.company.b").exists());
    assert_eq!(
        boot(&folder, Launch::Continue)
            .world()
            .resource::<GameState>()
            .cash,
        balance
    );
    perform(
        w,
        &mut job,
        &[Guide, Retainer, Shield, Door, Startup, LoadTest, HandBack],
        0.99,
    );
    w.resource_mut::<GameClock>().pause();
    watch_build(w);
    assert!(!folder.0.join("kwtycoon.company.b").exists());
    w.resource_mut::<GameClock>().set_speed(GameSpeed::Fast);
    // No mouse edge or delayed debounce tick is needed.
    watch_build(w);
    let mut resumed = boot(&folder, Launch::Continue);
    let w = resumed.world_mut();
    restore(w);
    let c = w.get::<Charger>(charger(w, SiteId(1))).unwrap();
    assert_eq!(c.connectors.finish, 2);
    assert_eq!(c.connectors.revision, [0, 1]);
    assert_eq!(c.connectors.reinforced_guide, [false, true]);
    assert_eq!(c.connectors.heads[0].cycles, 11);
    assert!(c.can_accept_driver() && !c.connectors.service);
    assert_eq!(c.total_repair_opex, price);
    let game = w.resource::<GameState>();
    assert_eq!(game.cash, balance - price);
    let statement = game.ledger.daily_totals(game.ledger.current_date);
    assert_eq!(statement.repair_labor, 40.);
    assert_eq!(statement.repair_parts, price - 40.);
    assert!(!w.resource::<GameClock>().in_service());
}

#[test]
fn only_a_fatal_incident_can_retry_the_original_morning() {
    let folder = TestFolder::new();
    let mut app = boot(&folder, Launch::New);
    app.add_message::<SaveAction>();
    let w = app.world_mut();
    add_sites(w, &[SiteArchetype::ParkingLot]);
    watch_build(w);
    let balance = w.resource::<GameState>().cash;
    let mut job = open_work_order(w);
    perform(w, &mut job, &[Action::Finish(1), Action::Door], 0.);
    w.resource_mut::<GameClock>().pause();
    w.write_message(SaveAction::RetryService);
    actions(w);
    assert!(matches!(
        w.resource::<NextState<AppState>>(),
        NextState::Unchanged
    ));
    w.resource_mut::<GameClock>().resume();
    perform(w, &mut job, &[Action::ContinueLive], 0.);
    assert!(w.resource::<GameClock>().is_paused());
    assert!(w.resource::<GameState>().cash < balance);
    for request in [SaveAction::Save, SaveAction::Continue, SaveAction::Menu] {
        w.write_message(request);
        actions(w);
        assert!(matches!(
            w.resource::<NextState<AppState>>(),
            NextState::Unchanged
        ));
    }
    assert!(w.resource::<CompanySaves>().can_retry_service());
    w.write_message(SaveAction::RetryService);
    actions(w);
    assert!(matches!(
        w.resource::<NextState<AppState>>(),
        NextState::Pending(AppState::Loading)
    ));
    assert!(matches!(w.resource::<Launch>(), Launch::Continue));
    assert!(!folder.0.join("kwtycoon.company.b").exists());
    let mut resumed = boot(&folder, *w.resource::<Launch>());
    let w = resumed.world_mut();
    restore(w);
    let c = w.get::<Charger>(charger(w, SiteId(1))).unwrap();
    assert!(!c.connectors.service && c.can_accept_driver());
    assert_eq!(c.connectors.finish, 0);
    assert_eq!(w.resource::<GameState>().cash, balance);
    assert!(!w.resource::<GameClock>().in_service());
    assert!(w.resource::<TechnicianState>().is_available());
}

#[test]
fn delayed_station_switch_is_saved_and_reopening_cannot_unmute_the_device() {
    let folder = TestFolder::new();
    let mut app = boot(&folder, Launch::New);
    let w = app.world_mut();
    add_sites(w, &[SiteArchetype::ParkingLot, SiteArchetype::Marina]);
    w.resource_mut::<MultiSiteManager>()
        .switch_to_site(SiteId(1))
        .unwrap();
    w.resource_mut::<SoundEnabled>().0 = true;
    watch_build(w);
    // Rent and site-switch messages can land on successive frames. There
    // need not be a second pointer event before the user reloads.
    w.resource_mut::<MultiSiteManager>()
        .switch_to_site(SiteId(2))
        .unwrap();
    watch_build(w);
    let mut fresh = boot(&folder, Launch::Continue);
    restore(fresh.world_mut());
    assert_eq!(
        fresh.world().resource::<MultiSiteManager>().viewed_site_id,
        Some(SiteId(2))
    );
    assert!(!fresh.world().resource::<SoundEnabled>().0);
}

#[test]
fn real_map_company_restores_hardware_and_site_scoped_dispatches() {
    let folder = TestFolder::new();
    let mut app = boot(&folder, Launch::New);
    let w = app.world_mut();
    add_sites(w, SiteArchetype::all_variants());
    let ids = [SiteId(1), SiteId(2)].map(|site| {
        let e = charger(w, site);
        w.get_mut::<Charger>(e).unwrap().current_fault = Some(FaultType::CableDamage);
        let request = w
            .resource_mut::<RepairRequestRegistry>()
            .create_or_update_for_fault(
                e,
                "chg_01".into(),
                site,
                FaultType::CableDamage,
                171.,
                RepairRequestSource::ManualDispatch,
            );
        w.resource_mut::<RepairRequestRegistry>()
            .mark_dispatch_costs_recorded(request);
        (e, request)
    });
    let [(old1, r1), (old2, r2)] = ids;
    let mut tech = w.resource_mut::<TechnicianState>();
    tech.begin_en_route(r1, old1, SiteId(1), 120., 65.);
    assert!(tech.queue_dispatch(r2, old2, "chg_01".into(), SiteId(2)));
    let guard = charger(w, SiteId(5));
    w.resource_mut::<HeroAssignment>().assign(SiteId(5), guard);
    let mut contracts = w.resource_mut::<FleetContractManager>();
    contracts.available = crate::resources::fleet::builtin_fleet_contracts();
    let contract_id = contracts.available[0].id.clone();
    assert!(contracts.accept_contract(&contract_id, 1));
    contracts.active[0].breaches_total = 2;
    let cash = w.resource::<GameState>().cash;
    // The inactive sites need live equipment bindings too. A new
    // world will have different entity IDs, even on an identical map.
    let count = w.query::<&Transformer>().iter(w).count();
    assert!(count > 1);
    for mut unit in w.query::<&mut Transformer>().iter_mut(w) {
        unit.current_temp_c = 68.;
    }
    let original = Company::capture(w, false);
    assert!(original.valid());
    let json = serde_json::to_vec(&original).unwrap();
    assert!(serde_json::from_slice::<Company>(&json).unwrap().valid());
    assert!(checkpoint(w, false, false));
    let paths = std::fs::read_dir(&folder.0).unwrap();
    let size = paths
        .map(|f| f.unwrap().metadata().unwrap().len())
        .sum::<u64>();
    assert!(size < 128 * 1024, "A full campaign save used {size} bytes");
    drop(app);

    let mut app = boot(&folder, Launch::Continue);
    let w = app.world_mut();
    for _ in 0..100 {
        w.spawn_empty();
    }
    restore(w);
    let (first, second) = (charger(w, SiteId(1)), charger(w, SiteId(2)));
    assert_ne!(old1, first);
    assert_ne!(old2, second);
    assert_eq!(
        w.resource::<ChargerIndex>().count(),
        SiteArchetype::all_variants().len()
    );
    assert_eq!(w.query::<&Transformer>().iter(w).count(), count);
    for (e, unit) in w.query::<(Entity, &Transformer)>().iter(w) {
        let parent = w
            .get::<ChildOf>(e)
            .expect("a restored transformer belongs to its lot");
        let site = w
            .resource::<MultiSiteManager>()
            .get_site(unit.site_id)
            .unwrap();
        assert_eq!(Some(parent.parent()), site.root_entity);
        let (x, y) = unit.grid_pos;
        assert_eq!(site.grid.get_transformer_at(x, y).unwrap().entity, Some(e));
        assert_eq!(unit.current_temp_c, 68.);
    }
    assert_eq!(w.resource::<GameState>().cash, cash);
    assert_eq!(w.resource::<PlayerProfile>().name, "Volt & Fils ⚡");
    assert_eq!(
        w.resource::<FleetContractManager>().active[0].breaches_total,
        2
    );
    assert!(
        w.resource::<AchievementState>()
            .is_unlocked(AchievementKind::PlugAndPlay)
    );
    assert!(
        w.resource::<HeroAssignment>()
            .guards(SiteId(5), charger(w, SiteId(5)))
    );
    for (e, id) in [(first, r1), (second, r2)] {
        let repairs = w.resource::<RepairRequestRegistry>();
        assert_eq!(repairs.active_request_id_for_charger(e), Some(id));
        assert!(repairs.dispatch_costs_recorded(id));
    }
    let tech = w.resource::<TechnicianState>();
    assert_eq!(tech.active_charger(), Some(first));
    assert_eq!(tech.travel_remaining(), Some(120.));
    assert_eq!(tech.dispatch_queue[0].charger_entity, second);
    let sites = w.resource::<MultiSiteManager>();
    assert_eq!(
        sites.viewed_site_id,
        Some(SiteId(SiteArchetype::all_variants().len() as u32))
    );
    assert_eq!(
        sites.active_site().unwrap().archetype,
        SiteArchetype::Curbside
    );
    for (id, site) in sites.owned_sites_list() {
        assert_eq!(site.bess_state.soc_kwh, 129.);
        assert_eq!(site.solar_state.installed_kw_peak, 48.);
        assert!(site.site_upgrades.has_marketing);
        assert_eq!(site.service_strategy.pricing.flat.price_kwh, 0.61);
        let c = w.get::<Charger>(charger(w, id)).unwrap();
        assert_eq!(c.connectors.heads[0].cycles, 10 + id.0);
        assert_eq!(c.connectors.heads[0].flex, 0.42);
        assert!(c.anti_theft_cable);
    }
}

#[test]
fn a_checkpoint_cannot_overwrite_an_order_or_give_one_cabinet_two_live_jobs() {
    let folder = TestFolder::new();
    let mut app = boot(&folder, Launch::New);
    let w = app.world_mut();
    add_sites(w, &[SiteArchetype::ParkingLot]);
    let site = SiteId(1);
    let id = charger(w, site);
    let mut unit = w.get_mut::<Charger>(id).unwrap();
    unit.current_fault = Some(FaultType::CableDamage);
    unit.fault_occurred_at = Some(1.);
    let name = unit.id.clone();
    let mut requests = w.resource_mut::<RepairRequestRegistry>();
    let old = requests.create_or_update_for_fault(
        id,
        name.clone(),
        site,
        FaultType::CableDamage,
        0.,
        RepairRequestSource::ManualDispatch,
    );
    let new = requests.create_or_update_for_fault(
        id,
        name,
        site,
        FaultType::CableDamage,
        1.,
        RepairRequestSource::ManualDispatch,
    );
    let mut save = Company::capture(w, false);
    assert!(save.valid(), "a closed order can share the same cabinet");
    assert_eq!(save.equipment.repairs[0].id, old);
    assert_eq!(save.equipment.repairs[1].id, new);
    save.equipment.repairs[0].id = new;
    assert!(!save.valid(), "duplicate receipt ID");
    save.equipment.repairs[0] = save.equipment.repairs[1].clone();
    save.equipment.repairs[0].id = old;
    assert!(!save.valid(), "ambiguous active job on restore");
}

#[test]
fn closing_and_reopening_at_year_end_matches_continue_without_repeating_settlement() {
    let folder = TestFolder::new();
    let mut app = boot(&folder, Launch::New);
    let w = app.world_mut();
    add_sites(w, &[SiteArchetype::FleetDepot]);
    let mut clock = GameClock::default();
    clock.day = 30;
    clock.month = 12;
    clock.year = 3;
    clock.game_time = 86_400.;
    clock.day_ending = true;
    let mut game = w.resource_mut::<GameState>();
    game.ledger.current_date = clock.ledger_date();
    game.add_fleet_contract_revenue(427.30, "Express");
    game.add_fleet_penalty(24.67, "Express");
    game.add_carbon_credit_revenue(7.31);
    let balance = game.cash;
    let entries = game.ledger.transaction_count();
    w.insert_resource(clock);
    let mut fleet = w.resource_mut::<FleetContractManager>();
    fleet.available = crate::resources::fleet::builtin_fleet_contracts();
    let id = fleet.available[0].id.clone();
    assert!(fleet.accept_contract(&id, 28));
    let contract = &mut fleet.active[0];
    contract.breaches_total = 1;
    contract.vehicles_charged_today = 5;
    contract.window_spawned[0] = 5;
    let mut site = w.resource_mut::<MultiSiteManager>();
    let site = site.active_site_mut().unwrap();
    site.sessions_today = 5;
    site.total_sessions = 167;
    site.energy_delivered_kwh_today = 170.;
    let id = charger(w, SiteId(1));
    let mut c = w.get_mut::<Charger>(id).unwrap();
    c.is_charging = true;
    c.connectors.engaged = Some(0);
    c.energy_delivered_kwh_today = 79.;
    w.resource_mut::<BuildState>().is_open = true;

    checkpoint_day_end(w);
    assert_eq!(w.resource::<CompanySaves>().status, SaveStatus::Saved);
    assert_eq!(
        w.resource::<GameClock>().day,
        30,
        "The open report is still for yesterday"
    );
    assert!(checkpoint(w, true, true), "manual retry at the report");
    w.run_system_once(crate::states::day_end::interactions::on_exit_day_end)
        .unwrap();
    let mut resumed = boot(&folder, Launch::Continue);
    let cold = resumed.world_mut();
    restore(cold);
    for world in [w, cold] {
        let clock = world.resource::<GameClock>();
        assert_eq!((clock.day, clock.month, clock.year), (1, 1, 4));
        assert_eq!(clock.game_time, 0.);
        assert!(!world.resource::<BuildState>().is_open);
        let game = world.resource::<GameState>();
        assert_eq!(game.cash, balance);
        assert_eq!(game.ledger.transaction_count(), entries);
        assert_eq!(game.ledger.current_date, clock.ledger_date());
        let fleet = &world.resource::<FleetContractManager>().active[0];
        assert_eq!(fleet.breaches_total, 1);
        assert_eq!(fleet.vehicles_charged_today, 0);
        assert_eq!(fleet.window_spawned[0], 0);
        let site = world.resource::<MultiSiteManager>().active_site().unwrap();
        assert_eq!(site.sessions_today, 0);
        assert_eq!(site.total_sessions, 167);
        assert_eq!(site.energy_delivered_kwh_today, 0.);
        let c = world.get::<Charger>(charger(world, SiteId(1))).unwrap();
        assert!(!c.is_charging);
        assert_eq!(c.connectors.engaged, None);
        assert_eq!(c.connectors.heads[0].cycles, 11);
        assert_eq!(c.energy_delivered_kwh_today, 0.);
    }
    assert_eq!(
        app.world().resource::<CarbonCreditMarket>().rate_per_kwh(),
        resumed
            .world()
            .resource::<CarbonCreditMarket>()
            .rate_per_kwh()
    );
}

#[test]
fn a_late_ticket_has_the_same_remaining_time_and_single_penalty_after_reload() {
    use crate::{
        components::{Ticket, TicketStatus},
        events::TicketEscalatedEvent,
        observers::{ChargerFaulted, on_charger_fault_global},
    };
    let folder = TestFolder::new();
    let mut app = boot(&folder, Launch::New);
    app.add_observer(on_charger_fault_global);
    let w = app.world_mut();
    add_sites(w, &[SiteArchetype::ParkingLot]);
    let mut clock = w.resource_mut::<GameClock>();
    clock.day = 2;
    clock.game_time = 86_280.;
    clock.total_game_time = 86_400. + clock.game_time;
    let date = clock.ledger_date();
    w.resource_mut::<GameState>().ledger.current_date = date;
    w.trigger(ChargerFaulted {
        entity: charger(w, SiteId(1)),
        charger_id: "chg_01".into(),
        fault_type: FaultType::CableDamage,
    });
    w.flush();
    let mut clock = w.resource_mut::<GameClock>();
    clock.game_time += 60.;
    clock.total_game_time += 60.;
    let midnight = clock.total_game_time;
    checkpoint_day_end(w);
    w.run_system_once(crate::states::day_end::interactions::on_exit_day_end)
        .unwrap();
    let mut resumed = boot(&folder, Launch::Continue);
    restore(resumed.world_mut());
    for game in [&mut app, &mut resumed] {
        game.add_message::<TicketEscalatedEvent>();
        let w = game.world_mut();
        let mut tickets = w.query::<&Ticket>();
        let ticket = tickets.single(w).unwrap();
        assert_eq!(ticket.id, "TKT-0001");
        assert_eq!(ticket.time_until_breach(midnight), 60.);
        assert_eq!(
            w.resource_mut::<TicketCounter>().generate_next(),
            "TKT-0002"
        );
        let balance = w.resource::<GameState>().cash;
        for seconds in [0., 59., 60., 90.] {
            let mut clock = w.resource_mut::<GameClock>();
            clock.game_time = seconds;
            clock.total_game_time = midnight + seconds;
            w.run_system_once(systems::ticket_sla_system).unwrap();
            let expired = seconds >= 60.;
            let state = w.resource::<GameState>();
            assert_eq!(state.tickets_escalated, i32::from(expired));
            assert_eq!(state.cash, if expired { balance - 25. } else { balance });
            assert_eq!(
                tickets.single(w).unwrap().status == TicketStatus::Escalated,
                expired
            );
        }
    }
}

#[test]
fn both_decks_open_once_and_a_late_pause_preserves_the_opening_checkpoint() {
    use crate::ui::sidebar::{StartDayButton, handle_start_day_button};
    let folder = TestFolder::new();
    let mut app = boot(&folder, Launch::New);
    let w = app.world_mut();
    add_sites(w, &[SiteArchetype::ParkingLot]);
    watch_build(w);
    let site_id = w.resource::<MultiSiteManager>().viewed_site_id;
    let mut build = w.resource_mut::<BuildState>();
    build.is_dragging = true;
    build.last_placed_tile = Some((4, 5));
    let mut game = w.resource_mut::<GameState>();
    game.daily_history.current_day.site_id = None;
    game.add_charging_revenue(31.);
    let at_open = game.cash;
    w.spawn((StartDayButton, Interaction::Pressed));
    w.spawn((StartDayButton, Interaction::Pressed));
    app.add_systems(Update, handle_start_day_button)
        .add_systems(PostUpdate, |mut next: ResMut<NextState<AppState>>| {
            crate::states::request_pause(&mut next);
        })
        .add_systems(Last, watch_build);
    app.update();
    let w = app.world();
    let build = w.resource::<BuildState>();
    assert!(build.is_open && !build.is_dragging && build.last_placed_tile.is_none());
    assert!(!w.resource::<GameClock>().is_paused());
    assert_eq!(
        w.resource::<GameState>().daily_history.current_day.site_id,
        site_id
    );
    assert!(matches!(
        w.resource::<NextState<AppState>>(),
        NextState::Pending(AppState::Paused)
    ));
    let loaded = boot(&folder, Launch::Continue);
    assert_eq!(loaded.world().resource::<GameState>().cash, at_open);
    assert!(!loaded.world().resource::<BuildState>().is_open);
    assert_eq!(loaded.world().resource::<GameClock>().game_time, 0.);
}

#[test]
fn continuing_after_scrapping_a_transformer_still_requires_a_replacement() {
    let folder = TestFolder::new();
    let mut app = boot(&folder, Launch::New);
    let w = app.world_mut();
    add_sites(w, &[SiteArchetype::ParkingLot]);
    let mut bank = w.query::<&mut Transformer>().single_mut(w).unwrap();
    bank.destroyed = true;
    let (x, y) = bank.grid_pos;
    w.run_system_once(systems::sync_site_supply).unwrap();
    w.resource_mut::<MultiSiteManager>()
        .active_site_mut()
        .unwrap()
        .grid
        .sell(x, y)
        .unwrap();
    w.run_system_once(systems::sync_transformers_with_grid)
        .unwrap();
    assert!(w.query::<&Transformer>().iter(w).next().is_none());
    watch_build(w);

    let mut loaded = boot(&folder, Launch::Continue);
    let w = loaded.world_mut();
    restore(w);
    w.run_system_once(systems::sync_site_supply).unwrap();
    let mut sites = w.resource_mut::<MultiSiteManager>();
    let site = sites.active_site_mut().unwrap();
    assert!(site.grid.transformer_outage() && !site.supply.energized());
    site.grid.place_transformer(x, y, 500.).unwrap();
    w.run_system_once(systems::sync_transformers_with_grid)
        .unwrap();
    w.run_system_once(systems::sync_site_supply).unwrap();
    assert!(
        w.resource::<MultiSiteManager>()
            .active_site()
            .unwrap()
            .supply
            .energized()
    );
}

#[test]
fn each_strategy_edit_survives_closed_station_autosave_and_continue() {
    use StrategyControl as Edit;
    // Keep each edit isolated. A coincidental cash, grid or mode change
    // could otherwise trigger the save and hide a missing stamp input.
    let settings = |site: &SiteState| {
        serde_json::to_value((
            &site.service_strategy,
            site.bess_state.mode,
            site.bess_state.peak_shave_threshold,
        ))
        .unwrap()
    };
    for control in [
        Edit::EnergyPrice,
        Edit::IdleFee,
        Edit::VideoAdPrice,
        Edit::PowerDensity,
        Edit::Maintenance,
        Edit::SolarExportPolicy,
        Edit::PricingMode,
        Edit::TouOffPeakPrice,
        Edit::TouOnPeakPrice,
        Edit::CostPlusMarkup,
        Edit::CostPlusFloor,
        Edit::CostPlusCeiling,
        Edit::SurgeBasePrice,
        Edit::SurgeMultiplier,
        Edit::SurgeThreshold,
        Edit::WarrantyTier,
        Edit::BessMode,
        Edit::PeakShaveThreshold,
    ] {
        let folder = TestFolder::new();
        let mut app = boot(&folder, Launch::New);
        let w = app.world_mut();
        add_sites(w, &[SiteArchetype::ParkingLot]);
        {
            let mut sites = w.resource_mut::<MultiSiteManager>();
            let site = sites.active_site_mut().unwrap();
            site.site_upgrades.has_dynamic_pricing = true;
            site.site_upgrades.has_advanced_power_management = true;
            site.bess_state.mode = BessMode::PeakShaving;
            site.bess_state.peak_shave_threshold = 0.60;
            site.service_strategy.pricing.mode = match control {
                Edit::TouOffPeakPrice | Edit::TouOnPeakPrice => PricingMode::TouLinked,
                Edit::CostPlusMarkup | Edit::CostPlusFloor | Edit::CostPlusCeiling => {
                    PricingMode::CostPlus
                }
                Edit::SurgeBasePrice | Edit::SurgeMultiplier | Edit::SurgeThreshold => {
                    PricingMode::DemandResponsive
                }
                _ => PricingMode::Flat,
            };
        }
        watch_build(w);
        let expected = {
            let mut sites = w.resource_mut::<MultiSiteManager>();
            let site = sites.active_site_mut().unwrap();
            let before = settings(site);
            control
                .adjust(site, false)
                .unwrap_or_else(|reason| panic!("{control:?}: {reason}"));
            let after = settings(site);
            assert_ne!(before, after, "{control:?}");
            after
        };
        w.resource_mut::<Time>()
            .advance_by(std::time::Duration::from_secs(1));
        watch_build(w);
        let loaded = boot(&folder, Launch::Continue);
        let sites = loaded.world().resource::<MultiSiteManager>();
        assert_eq!(
            settings(sites.active_site().unwrap()),
            expected,
            "{control:?}"
        );
    }
}

#[test]
fn last_closed_build_is_recoverable_while_time_and_sales_advance() {
    let folder = TestFolder::new();
    let mut app = boot(&folder, Launch::New);
    let w = app.world_mut();
    add_sites(w, &[SiteArchetype::ParkingLot]);
    watch_build(w);
    let first = w.resource::<CompanySaves>().summary.as_ref().unwrap().cash;
    let mut manager = w.resource_mut::<MultiSiteManager>();
    manager
        .active_site_mut()
        .unwrap()
        .service_strategy
        .pricing
        .flat
        .price_kwh = 0.93;
    w.resource_mut::<BuildState>().is_open = true;
    watch_build(w);
    w.resource_mut::<GameClock>().game_time = 32_000.;
    w.resource_mut::<GameState>().add_charging_revenue(73.);
    watch_build(w);
    let loaded = boot(&folder, Launch::Continue);
    assert_eq!(loaded.world().resource::<GameState>().cash, first);
    assert_eq!(loaded.world().resource::<GameClock>().game_time, 0.);
    assert_eq!(
        loaded
            .world()
            .resource::<MultiSiteManager>()
            .active_site()
            .unwrap()
            .service_strategy
            .pricing
            .flat
            .price_kwh,
        0.93
    );
}

#[test]
fn corrupt_head_recovers_older_company_without_paying_or_overwriting_during_setup() {
    let folder = TestFolder::new();
    let mut app = boot(&folder, Launch::New);
    let w = app.world_mut();
    add_sites(w, &[SiteArchetype::Marina]);
    assert!(checkpoint(w, false, false));
    let first = w.resource::<GameState>().cash;
    w.resource_mut::<GameState>().add_ad_revenue(12.);
    assert!(checkpoint(w, false, false));
    let backup = folder.0.join("kwtycoon.company.a");
    let head = folder.0.join("kwtycoon.company.b");
    let good = std::fs::read(&backup).unwrap();
    std::fs::write(&head, [255, 0, 127]).unwrap();
    let mut recovery = boot(&folder, Launch::Home);
    let w = recovery.world_mut();
    let saves = w.resource::<CompanySaves>();
    assert_eq!(saves.status, SaveStatus::Recovered);
    assert_eq!(saves.summary.as_ref().unwrap().cash, first);
    assert!(saves.show_continue);
    w.insert_resource(SetupStep::CharacterSelection);
    watch_build(w);
    assert_eq!(std::fs::read(&backup).unwrap(), good);
    assert_eq!(std::fs::read(&head).unwrap(), [255, 0, 127]);
    // Both broken. Creating a station must not silently replace the player's only copies.
    std::fs::write(&backup, b"KWT5:truncated").unwrap();
    let mut replacement = boot(&folder, Launch::New);
    let w = replacement.world_mut();
    assert!(w.resource::<CompanySaves>().needs_confirmation_save());
    add_sites(w, &[SiteArchetype::ScooterHub]);
    assert!(!checkpoint(w, false, false));
    assert_eq!(std::fs::read(&backup).unwrap(), b"KWT5:truncated");
    assert!(checkpoint(w, false, true));
    let fresh = boot(&folder, Launch::Continue);
    assert_eq!(
        fresh
            .world()
            .resource::<MultiSiteManager>()
            .active_site()
            .unwrap()
            .archetype,
        SiteArchetype::ScooterHub
    );
}

#[test]
fn concurrent_save_failed_write_and_newer_formats_preserve_disk_data() {
    let folder = TestFolder::new();
    let mut owner = boot(&folder, Launch::New);
    let w = owner.world_mut();
    add_sites(w, &[SiteArchetype::ParkingLot]);
    assert!(checkpoint(w, false, false));
    let mut stale = boot(&folder, Launch::Continue);
    restore(stale.world_mut());
    let backup = folder.0.join("kwtycoon.company.a");
    let original = std::fs::read(&backup).unwrap();
    let tmp = folder.0.join("kwtycoon.company.b.tmp");
    std::fs::create_dir(&tmp).unwrap();
    w.resource_mut::<GameState>().add_ad_revenue(15.);
    assert!(!checkpoint(w, false, false));
    assert!(matches!(
        w.resource::<CompanySaves>().status,
        SaveStatus::Failed(_)
    ));
    assert_eq!(std::fs::read(&backup).unwrap(), original);
    std::fs::remove_dir(tmp).unwrap();
    assert!(checkpoint(w, false, true));
    assert!(!checkpoint(stale.world_mut(), false, true));
    let head = folder.0.join("kwtycoon.company.b");
    assert_eq!(std::fs::read(&backup).unwrap(), original);
    std::fs::write(&head, b"KWT5:newer").unwrap();
    let mut old_version = boot(&folder, Launch::New);
    let w = old_version.world_mut();
    add_sites(w, &[SiteArchetype::Marina]);
    assert!(!checkpoint(w, false, true));
    assert_eq!(std::fs::read(&head).unwrap(), b"KWT5:newer");
    assert_eq!(std::fs::read(&backup).unwrap(), original);
}

#[test]
fn new_game_confirmation_does_not_authorize_replacing_a_newer_company() {
    let folder = TestFolder::new();
    let mut owner = boot(&folder, Launch::New);
    let w = owner.world_mut();
    add_sites(w, &[SiteArchetype::ParkingLot]);
    assert!(checkpoint(w, false, false));
    let mut other = boot(&folder, Launch::Home);
    let second = other.world_mut();
    let displayed = second
        .resource::<CompanySaves>()
        .summary
        .as_ref()
        .unwrap()
        .cash;
    w.resource_mut::<GameState>().add_ad_revenue(75.);
    assert!(checkpoint(w, false, false));
    second.insert_resource(Launch::New);
    lifecycle::launch(second);
    let review = second.resource::<CompanySaves>();
    assert!(review.show_continue);
    assert_eq!(review.summary.as_ref().unwrap().cash, displayed + 75.);
    assert!(matches!(review.status, SaveStatus::Failed(_)));
    // After reviewing the latest company, the same confirmation may proceed.
    second.insert_resource(Launch::New);
    lifecycle::launch(second);
    assert!(!second.resource::<CompanySaves>().show_continue);
    assert_eq!(second.resource::<CompanySaves>().status, SaveStatus::Idle);
}

#[test]
fn parallel_weekly_attempts_merge_the_best_result_at_save_time() {
    use crate::weekly::{WeeklyScore, fixture};
    let folder = TestFolder::new();
    let current = Weekly::preview(WeeklyChoice::Current);
    let mut tabs = [(); 3].map(|_| boot(&folder, Launch::Home));
    let scores = [
        WeeklyScore {
            served: 3,
            profit: 17.55,
        },
        WeeklyScore {
            served: 2,
            profit: 120.,
        },
        WeeklyScore {
            served: 3,
            profit: 17.56,
        },
    ];
    for (tab, score) in tabs.iter_mut().zip(scores) {
        fixture(tab.world_mut(), current.clone(), Some(score));
    }
    for (tab, (winner, improved)) in tabs.iter_mut().zip([(0, true), (0, false), (2, true)]) {
        let world = tab.world_mut();
        checkpoint_day_end(world);
        assert_eq!(world.resource::<Weekly>().result_error(), None);
        assert_eq!(world.resource::<Weekly>().new_best(), improved);
        assert_eq!(
            world.resource::<WeeklyRecords>().best(&current),
            Some(scores[winner])
        );
        let fresh = boot(&folder, Launch::Home);
        assert_eq!(
            fresh.world().resource::<WeeklyRecords>().best(&current),
            Some(scores[winner])
        );
        assert_eq!(folder.0.join("kwtycoon.weekly.b").exists(), winner == 2);
    }
}

#[test]
fn weekly_records_survive_a_cold_boot_and_practice_never_touches_either_slot() {
    use crate::weekly::{WeeklyScore, fixture};
    let folder = TestFolder::new();
    let mut app = boot(&folder, Launch::New);
    let world = app.world_mut();
    add_sites(world, &[SiteArchetype::GasStation]);
    assert!(checkpoint(world, false, false));
    let balance = world.resource::<GameState>().cash;
    let bytes = |key: &str| std::fs::read(folder.0.join(format!("kwtycoon.{key}"))).unwrap();
    let saved = bytes("company.a");
    let current = Weekly::preview(WeeklyChoice::Current);
    let score = WeeklyScore {
        served: current.target / 2,
        profit: 137.55,
    };
    fixture(world, current.clone(), None);
    watch_build(world);
    checkpoint_day_end(world);
    assert!(!checkpoint(world, false, true));
    assert!(!folder.0.join("kwtycoon.weekly.a").exists());
    fixture(world, current.clone(), Some(score));
    checkpoint_day_end(world);
    assert!(world.resource::<Weekly>().new_best());
    assert_eq!(world.resource::<Weekly>().result_error(), None);
    let scored = bytes("weekly.a");
    let mut replay = boot(&folder, Launch::Home);
    let w = replay.world_mut();
    assert_eq!(w.resource::<WeeklyRecords>().best(&current), Some(score));
    let practice = Weekly::preview(WeeklyChoice::Practice(1));
    fixture(
        w,
        practice.clone(),
        Some(WeeklyScore {
            served: practice.target,
            profit: 1_000.,
        }),
    );
    checkpoint_day_end(w);
    assert_eq!(bytes("company.a"), saved);
    assert_eq!(bytes("weekly.a"), scored);
    assert!(!folder.0.join("kwtycoon.company.b").exists());
    assert!(!folder.0.join("kwtycoon.weekly.b").exists());
    let mut app = boot(&folder, Launch::Continue);
    let w = app.world_mut();
    restore(w);
    assert_eq!(w.resource::<WeeklyRecords>().best(&current), Some(score));
    assert_eq!(w.resource::<WeeklyRecords>().best(&practice), None);
    assert!(!w.resource::<Weekly>().active());
    assert_eq!(w.resource::<GameState>().cash, balance);
    assert_eq!(
        w.resource::<MultiSiteManager>()
            .active_site()
            .unwrap()
            .archetype,
        SiteArchetype::GasStation
    );
}

#[test]
fn repeated_autosave_failures_only_raise_one_warning_until_recovery() {
    let mut seen = None;
    let error = SaveStatus::Failed("Device full".into());
    assert!(new_failure(&mut seen, &error));
    assert!(!new_failure(&mut seen, &error));
    assert!(!new_failure(&mut seen, &SaveStatus::Saved));
    assert!(new_failure(&mut seen, &error));
}

#[test]
fn retries_do_not_resettle_or_resubmit_and_the_first_score_reply_is_stored() {
    let folder = TestFolder::new();
    let mut app = boot(&folder, Launch::New);
    let world = app.world_mut();
    add_sites(world, &[SiteArchetype::ParkingLot]);
    world.insert_resource(State::new(AppState::DayEnd));
    checkpoint_day_end(world);
    // Model the reply arriving after the closing report has opened.
    let score_id = "00000000-0000-0000-0000-000000000028";
    world.resource_mut::<PlayerProfile>().player_id = Some(score_id.to_owned());
    remember_player_id(world);
    let copy = std::fs::read(folder.0.join("kwtycoon.company.a")).unwrap();
    remember_player_id(world);
    assert!(checkpoint(world, true, true));
    assert_eq!(
        std::fs::read(folder.0.join("kwtycoon.company.a")).unwrap(),
        copy
    );
    let loaded = boot(&folder, Launch::Continue);
    let resumed = loaded.world();
    assert_eq!(
        resumed.resource::<PlayerProfile>().player_id.as_deref(),
        Some(score_id)
    );
    assert_eq!(resumed.resource::<GameClock>().day, 2);
    assert_eq!(
        resumed.resource::<CarbonCreditMarket>().rate_per_kwh(),
        world.resource::<MorningRate>().0.rate_per_kwh()
    );
    assert_eq!(
        resumed.resource::<GameState>().cash,
        world.resource::<GameState>().cash
    );
    assert_eq!(
        resumed.resource::<GameState>().ledger.transaction_count(),
        world.resource::<GameState>().ledger.transaction_count()
    );
}

#[test]
fn each_property_preserves_its_cart_location_and_spares_across_continue() {
    let folder = TestFolder::new();
    let mut app = boot(&folder, Launch::New);
    let world = app.world_mut();
    add_sites(
        world,
        &[
            SiteArchetype::ParkingLot,
            SiteArchetype::GasStation,
            SiteArchetype::Marina,
        ],
    );
    let pad = world
        .get::<Charger>(charger(world, SiteId(1)))
        .unwrap()
        .grid_position
        .unwrap();
    let mut sites = world.resource_mut::<MultiSiteManager>();
    let first = &mut sites.get_site_mut(SiteId(1)).unwrap().parts_cart;
    first.stop = CartStop::Bay(pad);
    first.consume(Spare::Cable);
    let second = &mut sites.get_site_mut(SiteId(2)).unwrap().parts_cart;
    second.stop = CartStop::Parked {
        point: Vec2::new(3.2, -8.1),
        yaw: 1.3,
    };
    second.consume(Spare::Kit);
    let expected =
        [SiteId(1), SiteId(2), SiteId(3)].map(|id| sites.get_site(id).unwrap().parts_cart);
    assert!(checkpoint(world, false, false));
    let mut loaded = boot(&folder, Launch::Continue);
    restore(loaded.world_mut());
    let loaded = loaded.world().resource::<MultiSiteManager>();
    assert_eq!(
        [SiteId(1), SiteId(2), SiteId(3)].map(|id| loaded.get_site(id).unwrap().parts_cart),
        expected
    );
    assert!(expected[2].full());
    assert_ne!(expected[0], expected[1]);
}

#[test]
fn broken_equipment_or_ledger_data_cannot_become_a_saved_company() {
    let folder = TestFolder::new();
    let mut app = boot(&folder, Launch::New);
    let world = app.world_mut();
    add_sites(world, &[SiteArchetype::ParkingLot]);
    assert!(checkpoint(world, false, false));
    let correct = world.resource::<GameState>().cash;
    world.resource_mut::<GameState>().cash += 100.;
    assert!(!checkpoint(world, false, true));
    world.resource_mut::<GameState>().cash = correct;
    let e = charger(world, SiteId(1));
    let mut c = world.get_mut::<Charger>(e).unwrap();
    c.connectors.engaged = Some(17);
    assert!(!checkpoint(world, false, true));
    let mut c = world.get_mut::<Charger>(e).unwrap();
    c.connectors.engaged = None;
    c.health = f32::NAN;
    assert!(!checkpoint(world, false, true));
    assert!(!folder.0.join("kwtycoon.company.b").exists());
    let mut loaded = boot(&folder, Launch::Continue);
    restore(loaded.world_mut());
    assert_eq!(loaded.world().resource::<GameState>().cash, correct);
}

#[test]
fn retrying_a_failed_weekly_result_can_only_write_a_weekly_record() {
    use crate::weekly::{WeeklyScore, fixture};
    let folder = TestFolder::new();
    let mut app = boot(&folder, Launch::New);
    app.add_message::<SaveAction>();
    let world = app.world_mut();
    let current = Weekly::preview(WeeklyChoice::Current);
    let score = WeeklyScore {
        served: current.target,
        profit: 19.79,
    };
    fixture(world, current.clone(), Some(score));
    world.insert_resource(State::new(AppState::DayEnd));
    let tmp = folder.0.join("kwtycoon.weekly.a.tmp");
    std::fs::create_dir(&tmp).unwrap();
    checkpoint_day_end(world);
    assert!(world.resource::<Weekly>().result_error().is_some());
    std::fs::remove_dir(tmp).unwrap();
    world.write_message(SaveAction::RetryScore);
    actions(world);
    assert_eq!(world.resource::<Weekly>().result_error(), None);
    let reopened = boot(&folder, Launch::Home);
    assert_eq!(
        reopened.world().resource::<WeeklyRecords>().best(&current),
        Some(score)
    );
    assert!(
        reopened
            .world()
            .resource::<CompanySaves>()
            .summary
            .is_none()
    );
}

#[test]
fn a_year_of_metered_sales_and_expenses_keeps_a_compact_balanced_history() {
    let folder = TestFolder::new();
    let mut app = boot(&folder, Launch::New);
    let world = app.world_mut();
    add_sites(world, SiteArchetype::all_variants());
    let mut clock = GameClock::default();
    let mut game = world.resource_mut::<GameState>();
    for day in 1..=360 {
        game.ledger.current_date = clock.ledger_date();
        for order in 0..40 {
            game.add_charging_revenue(((day * 63 + order * 532) % 4507) as f32 / 100. + 7.50);
        }
        game.add_energy_cost(day as f32 + 57.19);
        game.add_maintenance(3.41);
        clock.start_new_day();
    }
    game.ledger.current_date = clock.ledger_date();
    let cash = game.cash;
    let entries = game.ledger.transaction_count();
    world.insert_resource(clock);
    let start = std::time::Instant::now();
    assert!(checkpoint(world, false, false));
    let duration = start.elapsed();
    let size = std::fs::metadata(folder.0.join("kwtycoon.company.a"))
        .unwrap()
        .len();
    eprintln!("1-year checkpoint, {entries} transactions, {size} encoded bytes in {duration:?}");
    assert!(
        size < 1024 * 1024,
        "leave room for a second copy and site preferences"
    );
    let start = std::time::Instant::now();
    let continued = boot(&folder, Launch::Continue);
    eprintln!("1-year reload took {:?}", start.elapsed());
    let resumed = continued.world().resource::<GameState>();
    assert_eq!(resumed.cash, cash);
    assert_eq!(resumed.ledger.transaction_count(), entries);
    assert_eq!(
        resumed.ledger.journal,
        world.resource::<GameState>().ledger.journal
    );
    assert!(resumed.ledger.is_balanced());
    assert_eq!(continued.world().resource::<GameClock>().year, 2);
}

#[test]
fn explore_suspends_the_company_and_restores_continue_on_exit() {
    use crate::api::LeaderboardService;
    let folder = TestFolder::new();
    let mut app = boot_in_view(&folder, Launch::New, true);
    add_sites(app.world_mut(), &[SiteArchetype::ParkingLot]);
    watch_build(app.world_mut());
    let slot = folder.0.join("kwtycoon.company.a");
    let paid = std::fs::read(&slot).unwrap();
    let mut app = boot_in_view(&folder, Launch::Home, true);
    app.add_systems(Update, lifecycle::reset);
    app.update(); // first boot
    app.insert_resource(LeaderboardService::new("test"));
    app.insert_resource(SetupStep::CharacterSelection);
    app.world_mut().write_message(SaveAction::Explore);
    actions(app.world_mut());
    app.update();
    let w = app.world_mut();
    lifecycle::launch(w);
    assert!(!w.contains_resource::<LeaderboardService>());
    assert_eq!(w.resource::<CompanySaves>().status, SaveStatus::Disabled);
    assert!(w.resource::<CompanySaves>().summary.is_none());
    add_sites(w, &[SiteArchetype::GasStation]);
    watch_build(w);
    assert!(!checkpoint(w, false, true));
    w.write_message(SaveAction::Menu);
    actions(w);
    app.update();
    let w = app.world_mut();
    lifecycle::launch(w);
    assert!(w.contains_resource::<LeaderboardService>());
    assert!(w.resource::<CompanySaves>().show_continue);
    assert_eq!(std::fs::read(slot).unwrap(), paid);
    assert!(!folder.0.join("kwtycoon.company.b").exists());
    w.insert_resource(Launch::Continue);
    lifecycle::launch(w);
    assert_eq!(
        w.resource::<MultiSiteManager>()
            .active_site()
            .unwrap()
            .archetype,
        SiteArchetype::ParkingLot
    );
}
