//! Use two independent Bevy worlds and actual TMX layouts. Keeping the first
//! one running cannot accidentally make the second one pass.
use super::*;
use crate::{
    components::{Charger, FaultType, Transformer},
    hooks::{ChargerIndex, HooksPlugin},
    systems::{self, northstar_movement::queue_test::load_site},
};
use bevy::ecs::system::RunSystemOnce;
use std::path::PathBuf;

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
    let mut app = App::new();
    app.add_plugins(HooksPlugin)
        .insert_resource(Files::new(folder.device()))
        .insert_resource(AudioBackend(true))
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
            .rent_site(&listing, &default(), &default(), &default())
            .unwrap();
        site.id = id;
        let model = if kind == SiteArchetype::ScooterHub {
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
    let count = w.query::<&Transformer>().iter(w).count();
    let original = Company::capture(w, false);
    assert!(original.valid());
    let json = serde_json::to_vec(&original).unwrap();
    assert!(serde_json::from_slice::<Company>(&json).unwrap().valid());
    assert!(checkpoint(w, false, false));
    let paths = std::fs::read_dir(&folder.0).unwrap();
    let size = paths
        .map(|f| f.unwrap().metadata().unwrap().len())
        .sum::<u64>();
    assert!(size < 128 * 1024, "A five-map save used {size} bytes");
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
    assert_eq!(w.resource::<ChargerIndex>().count(), 5);
    assert_eq!(w.query::<&Transformer>().iter(w).count(), count);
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
    assert_eq!(sites.viewed_site_id, Some(SiteId(5)));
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
    std::fs::write(&backup, b"KWT1:truncated").unwrap();
    let mut replacement = boot(&folder, Launch::New);
    let w = replacement.world_mut();
    assert!(w.resource::<CompanySaves>().needs_confirmation_save());
    add_sites(w, &[SiteArchetype::ScooterHub]);
    assert!(!checkpoint(w, false, false));
    assert_eq!(std::fs::read(&backup).unwrap(), b"KWT1:truncated");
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
    std::fs::write(&head, b"KWT2:newer").unwrap();
    let mut old_version = boot(&folder, Launch::New);
    let w = old_version.world_mut();
    add_sites(w, &[SiteArchetype::Marina]);
    assert!(!checkpoint(w, false, true));
    assert_eq!(std::fs::read(&head).unwrap(), b"KWT2:newer");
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
