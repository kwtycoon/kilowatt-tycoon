//! Cross-version checkpoints and in-flight service orders. Chromium wrote
//! these synthetic companies before Garage and during an authorized repair.
//! Do not regenerate the fixtures using today's Rust types.
use super::*;
use crate::events::TechnicianDispatchEvent;
use std::time::Duration;

const PRE_GARAGE: &str = include_str!("fixtures/pre-garage.kwt");
const MARINA_ANT: &str = include_str!("fixtures/marina-ant.kwt");

#[test]
fn current_writer_round_trips_a_browser_repair_without_silent_schema_changes() {
    let folder = TestFolder::new();
    let dev = folder.device();
    std::fs::write(folder.0.join("kwtycoon.company.a"), MARINA_ANT.trim()).unwrap();
    let mut slot = Slot::company();
    // Compare parsed JSON, not just two Rust snapshots which would both
    // ignore a field removed by accident. Map ordering can vary by platform.
    let raw = |slot: &mut Slot| {
        slot.read::<serde_json::Value>(&dev, |_, _| true)
            .unwrap()
            .unwrap()
    };
    let original = raw(&mut slot);
    let company = slot.read(&dev, Company::prepare).unwrap().unwrap();
    let (_, unit, actor) = company.equipment.assignment.as_ref().unwrap();
    assert_eq!(unit, "chg_02");
    assert_eq!(actor.activity, HeroActivity::Repairing);
    assert_eq!(actor.cost, 200.);
    assert!(actor.progress() > 0.);
    slot.write(&dev, &company, false).unwrap();
    assert!(
        raw(&mut slot) == original,
        "KWT2 changed. Review the migration and writer version before shipping."
    );
}

#[test]
fn an_older_company_can_rent_canal_street_without_buying_it_on_load() {
    use crate::data::tiled_loader::parse_archetype;
    use bevy_ecs_tiled::prelude::tiled;

    let folder = TestFolder::new();
    std::fs::write(folder.0.join("kwtycoon.company.a"), PRE_GARAGE.trim_end()).unwrap();
    let company = Slot::company()
        .read(&folder.device(), Company::prepare)
        .unwrap()
        .unwrap();

    // The list of available properties comes from today's maps. The portfolio
    // and its installed equipment come from the browser's older save.
    let mut cache = SiteTemplateCache::default();
    let assets = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("assets");
    for &kind in SiteArchetype::all_variants() {
        let map = tiled::Loader::new()
            .load_tmx_map(assets.join(kind.map_path()))
            .unwrap();
        let (template, grid) = kwt_engine::grid::map::site_from_map(&map).unwrap();
        assert_eq!(parse_archetype(&template.archetype), Some(kind));
        if kind == SiteArchetype::Curbside {
            assert_eq!(grid.get_parking_bays().len(), 4);
            assert_eq!(grid.waiting_spaces, [(9, 10), (6, 2)]);
        }
        cache.templates.insert(kind, template);
    }
    cache.loaded = true;
    let mut world = World::new();
    world.init_resource::<PlayerProfile>();
    world.init_resource::<AchievementState>();
    world.init_resource::<MultiSiteManager>();
    world
        .resource_mut::<MultiSiteManager>()
        .populate_from_cache(&cache);
    company.install(&mut world);

    let sites = world.resource::<MultiSiteManager>();
    assert_eq!(
        sites.available_sites.len(),
        SiteArchetype::all_variants().len()
    );
    let street = sites
        .available_sites
        .iter()
        .find(|lot| lot.archetype == SiteArchetype::Curbside)
        .unwrap();
    assert_eq!(street.name, "Canal Street");
    assert_eq!((street.rent_cost, street.grid_capacity_kva), (8_000., 100.));
    assert!(!sites.owns_archetype(SiteArchetype::Curbside));
    assert_eq!(sites.active_site().unwrap().id, SiteId(1));
    assert_eq!(world.resource::<GameState>().cash, 997_000.);
}

#[test]
fn legacy_browser_company_upgrades_on_first_change_and_keeps_its_backup() {
    let folder = TestFolder::new();
    let a = folder.0.join("kwtycoon.company.a");
    let b = folder.0.join("kwtycoon.company.b");
    std::fs::write(&a, PRE_GARAGE.trim_end()).unwrap();
    let mut app = boot_in_view(&folder, Launch::Continue, true);
    let w = app.world_mut();
    restore(w);
    watch_build(w);
    assert!(!b.exists(), "opening the game must not spend a backup");
    assert_eq!(w.resource::<PlayerProfile>().name, "Joule Thief");
    assert_eq!(
        w.resource::<PlayerProfile>().character,
        Some(CharacterKind::Raccoon)
    );
    assert_eq!(w.resource::<GameState>().cash, 997_000.);
    let id = charger(w, SiteId(1));
    let mut c = w.get_mut::<Charger>(id).unwrap();
    assert_eq!(c.grid_position, Some((6, 5)));
    assert_eq!(c.rack, default());
    assert_eq!(c.last_hero_service, None);
    c.last_hero_service = Some(CharacterKind::Raccoon);
    c.connectors.heads[0].cycles = 53;
    w.resource_mut::<Time>().advance_by(Duration::from_secs(1));
    watch_build(w);
    assert_eq!(std::fs::read_to_string(&a).unwrap(), PRE_GARAGE.trim_end());
    assert!(std::fs::read_to_string(&b).unwrap().starts_with("KWT2:4:"));
    drop(app);

    let mut app = boot_in_view(&folder, Launch::Continue, true);
    let w = app.world_mut();
    restore(w);
    let c = w.get::<Charger>(charger(w, SiteId(1))).unwrap();
    assert_eq!(c.last_hero_service, Some(CharacterKind::Raccoon));
    assert_eq!(c.connectors.heads[0].cycles, 53);
    assert_eq!(w.resource::<GameState>().cash, 997_000.);
}

fn marina(w: &mut World) -> Entity {
    add_sites(w, &[SiteArchetype::Marina]);
    w.resource_mut::<PlayerProfile>().character = Some(CharacterKind::Ant);
    let id = charger(w, SiteId(1));
    let mut c = w.get_mut::<Charger>(id).unwrap();
    c.current_fault = Some(FaultType::GroundFault);
    c.fault_occurred_at = Some(0.);
    c.rack.filter.zones = [0.3, 0.25, 0.5];
    c.rack.modules[0].wear = 0.44;
    let pad = c.grid_position.unwrap();
    w.resource_mut::<MultiSiteManager>()
        .active_site_mut()
        .unwrap()
        .parts_cart
        .stop = CartStop::Bay(pad);
    id
}

fn reopen(folder: &TestFolder) -> App {
    let mut app = boot_in_view(folder, Launch::Continue, true);
    for _ in 0..20 {
        app.world_mut().spawn_empty();
    }
    restore(app.world_mut());
    app
}

#[test]
fn ant_can_finish_a_saved_preopening_repair_once_on_the_same_cabinet() {
    let folder = TestFolder::new();
    let mut app = boot_in_view(&folder, Launch::New, true);
    let w = app.world_mut();
    let first = marina(w);
    let cash = w.resource::<GameState>().cash;
    w.resource_mut::<HeroAssignment>()
        .assign_repair(SiteId(1), first);
    w.resource_mut::<Time>()
        .advance_by(Duration::from_millis(100));
    w.run_system_once(systems::hero_repair_system).unwrap();
    let progress = w.resource::<HeroAssignment>().progress();
    assert!((0.0..1.).contains(&progress) && progress > 0.);
    assert_eq!(w.resource::<GameState>().cash, cash);
    assert!(checkpoint(w, false, false));
    drop(app);

    let mut app = reopen(&folder);
    let w = app.world_mut();
    let id = charger(w, SiteId(1));
    assert_ne!(first, id);
    let hero = w.resource::<HeroAssignment>();
    assert!(hero.guards(SiteId(1), id));
    assert_eq!(hero.progress(), progress);
    assert_eq!(hero.cost, 200.);
    assert_eq!(w.resource::<GameState>().cash, cash);
    w.resource_mut::<Time>().advance_by(Duration::from_secs(60));
    for _ in 0..2 {
        w.run_system_once(systems::hero_repair_system).unwrap();
    }
    assert!(
        w.resource::<RepairRequestRegistry>()
            .active_for_charger(id)
            .is_none()
    );
    assert_eq!(w.resource::<GameState>().cash, cash - 200.);
    assert_eq!(w.resource::<GameClock>().game_time, 0.);
    assert!(checkpoint(w, false, false));
    drop(app);

    let mut app = reopen(&folder);
    let w = app.world_mut();
    w.run_system_once(systems::hero_repair_system).unwrap();
    let c = w.get::<Charger>(charger(w, SiteId(1))).unwrap();
    assert_eq!(c.current_fault, None);
    assert_eq!(c.last_hero_service, Some(CharacterKind::Ant));
    assert_eq!(c.total_repair_opex, 200.);
    assert_eq!(c.rack.modules[0].wear, 0.44);
    assert_eq!(c.rack.filter.zones, [0.3, 0.25, 0.5]);
    assert_eq!(w.resource::<GameState>().cash, cash - 200.);
}

#[test]
fn technician_booked_before_opening_keeps_the_rate_and_bills_parts_once() {
    let folder = TestFolder::new();
    let mut app = boot_in_view(&folder, Launch::New, true);
    app.add_message::<TechnicianDispatchEvent>();
    let w = app.world_mut();
    let first = marina(w);
    let cash = w.resource::<GameState>().cash;
    w.resource_mut::<HeroAssignment>().assign(SiteId(1), first);
    let request_id = w
        .resource_mut::<RepairRequestRegistry>()
        .create_or_update_for_fault(
            first,
            "chg_01".into(),
            SiteId(1),
            FaultType::GroundFault,
            0.,
            RepairRequestSource::ManualDispatch,
        );
    w.write_message(TechnicianDispatchEvent {
        request_id,
        charger_id: "chg_01".into(),
        charger_entity: first,
    });
    w.run_system_once(systems::dispatch_technician_system)
        .unwrap();
    assert_eq!(w.resource::<TechnicianState>().queue_len(), 1);
    assert_eq!(w.resource::<GameState>().cash, cash);
    w.resource_mut::<HeroAssignment>().clear();
    assert!(checkpoint(w, false, false));
    drop(app);

    let mut app = reopen(&folder);
    app.add_message::<TechnicianDispatchEvent>();
    let w = app.world_mut();
    let id = charger(w, SiteId(1));
    assert_ne!(id, first);
    w.run_system_once(systems::dispatch_technician_system)
        .unwrap();
    let tech = w.resource::<TechnicianState>();
    assert!(tech.is_charger_queued(id));
    assert_eq!(tech.active_charger(), None);
    assert_eq!(w.resource::<GameState>().cash, cash);
    let req = w
        .resource::<RepairRequestRegistry>()
        .active_for_charger(id)
        .unwrap();
    assert_eq!(req.id, request_id);
    assert_eq!(
        req.field_rate,
        Some(TechnicianRate::Watching(CharacterKind::Ant))
    );
    w.resource_mut::<BuildState>().is_open = true;
    for _ in 0..2 {
        w.run_system_once(systems::dispatch_technician_system)
            .unwrap();
    }
    let tech = w.resource::<TechnicianState>();
    assert_eq!(tech.queue_len(), 0);
    assert_eq!(tech.active_charger(), Some(id));
    assert_eq!(w.get::<Charger>(id).unwrap().total_repair_opex, 200.);
    assert_eq!(w.resource::<GameState>().cash, cash - 200.);
}

#[test]
fn upgrading_a_stalled_legacy_order_restores_the_post_without_buying_parts() {
    let folder = TestFolder::new();
    let mut app = boot_in_view(&folder, Launch::New, true);
    let w = app.world_mut();
    let id = marina(w);
    let cash = w.resource::<GameState>().cash;
    w.resource_mut::<HeroAssignment>()
        .assign_repair(SiteId(1), id);
    let mut v1 = Slot::new("company", 1);
    v1.write(&folder.device(), &Company::capture(w, false), false)
        .unwrap();
    drop(app);

    let mut app = reopen(&folder);
    let w = app.world_mut();
    let id = charger(w, SiteId(1));
    w.resource_mut::<Time>().advance_by(Duration::from_secs(60));
    w.run_system_once(systems::hero_repair_system).unwrap();
    let hero = w.resource::<HeroAssignment>();
    assert!(hero.guards(SiteId(1), id));
    assert!(!hero.requested);
    assert_eq!(
        w.get::<Charger>(id).unwrap().current_fault,
        Some(FaultType::GroundFault)
    );
    assert_eq!(w.resource::<GameState>().cash, cash);
    // An explicit command is still accepted in the same morning.
    w.resource_mut::<HeroAssignment>()
        .assign_repair(SiteId(1), id);
    w.run_system_once(systems::hero_repair_system).unwrap();
    assert_eq!(w.resource::<GameState>().cash, cash - 200.);
}

#[test]
fn downgrade_refuses_a_mixed_pair_and_weekly_scores_stay_independent() {
    let folder = TestFolder::new();
    let dev = folder.device();
    let a = folder.0.join("kwtycoon.company.a");
    let b = folder.0.join("kwtycoon.company.b");
    std::fs::write(&a, PRE_GARAGE.trim_end()).unwrap();
    let mut app = reopen(&folder);
    let w = app.world_mut();
    w.resource_mut::<GameState>().add_ad_revenue(50.);
    assert!(checkpoint(w, false, false));
    let current = std::fs::read(&b).unwrap();
    let mut old = Slot::new("company", 1);
    assert!(
        old.read::<Company>(&dev, Company::prepare)
            .unwrap_err()
            .contains("newer")
    );
    assert!(old.write(&dev, &Company::capture(w, false), true).is_err());
    Slot::weekly()
        .write(&dev, &WeeklyRecords::default(), false)
        .unwrap();
    let weekly = std::fs::read_to_string(folder.0.join("kwtycoon.weekly.a")).unwrap();
    assert!(weekly.starts_with("KWT1:1:"));
    assert_eq!(std::fs::read_to_string(a).unwrap(), PRE_GARAGE.trim_end());
    assert_eq!(std::fs::read(b).unwrap(), current);
}

#[test]
fn an_intact_but_incompatible_latest_company_is_never_silently_rolled_back() {
    let folder = TestFolder::new();
    let dev = folder.device();
    let mut slot = Slot::company();
    let mut app = boot(&folder, Launch::New);
    let w = app.world_mut();
    marina(w);
    let company = Company::capture(w, false);
    slot.write(&dev, &company, false).unwrap();
    // Reproduce an incompatible schema change with a completely valid
    // checksum. A missing required field is different from a torn write.
    let mut incompatible = serde_json::to_value(&company).unwrap();
    incompatible.as_object_mut().unwrap().remove("sites");
    slot.write(&dev, &incompatible, false).unwrap();
    let keys = ["kwtycoon.company.a", "kwtycoon.company.b"];
    let pair = || keys.map(|k| std::fs::read(folder.0.join(k)).unwrap());
    let before = pair();
    let mut next = boot(&folder, Launch::New);
    let w = next.world_mut();
    let ui = w.resource::<CompanySaves>();
    assert!(!ui.show_continue && !ui.needs_confirmation_save());
    assert!(matches!(&ui.status, SaveStatus::Failed(message) if message.contains("protected")));
    marina(w);
    assert!(!checkpoint(w, false, false));
    assert!(!checkpoint(w, false, true));
    assert_eq!(pair(), before);
}
