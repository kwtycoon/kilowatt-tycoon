//! Exercise real slot rotation, a live transition and an independent cold
//! boot against the same TMX installation.
use super::*;
use crate::components::SeveredCable;
use Action::{
    Barriers, Check, Directory, Door, Finish, Fit, Go, Guide, HandBack, LoadTest, Lock, Remove,
    Retainer, SelectCircuit, Shield, Startup, Suspend, Switch, Tag, Upgrade,
};
use Location::{Bay, Panel};

const OPEN: &[Action] = &[Suspend, Barriers, Go(Panel), Directory];
const EMPTY: &[Action] = &[
    Switch,
    Lock,
    Tag,
    Go(Bay),
    Check,
    Door,
    Shield,
    Guide,
    Retainer,
    Remove,
];
const CLOSE: &[Action] = &[
    Fit,
    Guide,
    Retainer,
    Shield,
    Door,
    Go(Panel),
    Tag,
    Lock,
    Switch,
    Go(Bay),
    Startup,
    LoadTest,
    Barriers,
    HandBack,
];

fn park(w: &mut World, order: &mut Order) {
    let mut state = SystemState::<Desk>::new(w);
    let mut desk = state.get_mut(w).unwrap();
    assert!(desk.can_suspend(order));
    assert!(desk.suspend(order).is_err(), "requires an explicit pause");
    desk.clock.pause();
    desk.suspend(order).unwrap();
    assert!(desk.suspend(order).is_err());
    assert!(desk.pending().is_none());
    desk.clock.set_speed(GameSpeed::Fast);
}

fn resume(w: &mut World) -> Order {
    let mut state = SystemState::<Desk>::new(w);
    let mut desk = state.get_mut(w).unwrap();
    let target = desk.pending().unwrap();
    let mut order = desk.resume().unwrap();
    assert_eq!(order.unit, target);
    assert!(desk.resume().is_err());
    desk.clock.set_speed(GameSpeed::Service);
    assert!(
        !desk.can_suspend(&order),
        "must advance before parking again"
    );
    assert!(order.work.recheck && !order.work.verified && order.work.lock && order.work.tag);
    assert!(
        order
            .affected()
            .all(|e| desk.units.get(e).unwrap().1.isolated)
    );
    assert!(order.work.act(Door, 0., || panic!("must recheck")).is_err());
    assert!(
        order
            .work
            .act(Shield, 0., || panic!("must recheck"))
            .is_err()
    );
    perform(w, &mut order, &[Check], 0.);
    assert!(order.work.verified && !order.work.recheck);
    order
}

#[test]
fn a_hold_requires_motion_to_finish_and_an_eligible_company() {
    let folder = TestFolder::new();
    let mut app = boot_in_view(&folder, Launch::New, true);
    let w = app.world_mut();
    add_sites(w, &[SiteArchetype::ParkingLot]);
    watch_build(w);
    let mut job = open_work_order(w);
    let mut desk = SystemState::<Desk>::new(w);
    assert!(!desk.get_mut(w).unwrap().can_suspend(&job));
    perform(w, &mut job, OPEN, 0.);
    perform(w, &mut job, &[Switch, Lock, Tag], 0.);
    assert!(!desk.get_mut(w).unwrap().can_suspend(&job));
    perform(
        w,
        &mut job,
        &[Go(Bay), Check, Door, Shield, Guide, Retainer],
        0.,
    );
    let mut system = SystemState::<(Desk, Commands)>::new(w);
    let (mut station, mut commands) = system.get_mut(w).unwrap();
    station
        .act(&mut job, Remove, &mut commands, || panic!("isolated"))
        .unwrap();
    assert!(!station.can_suspend(&job));
    job.work.tick(job.work.remaining);
    assert!(station.can_suspend(&job));
    w.resource_mut::<CompanySaves>().status = SaveStatus::Disabled;
    assert!(!desk.get_mut(w).unwrap().can_suspend(&job));
    w.resource_mut::<CompanySaves>().status = SaveStatus::Saved;
    crate::weekly::fixture(w, Weekly::preview(WeeklyChoice::Current), None);
    assert!(!desk.get_mut(w).unwrap().can_suspend(&job));
}

#[test]
fn a_cut_before_dispatch_survives_reloading_without_cutting_a_worn_cable_at_another_site() {
    let folder = TestFolder::new();
    let mut app = boot_in_view(&folder, Launch::New, true);
    let w = app.world_mut();
    add_sites(w, &[SiteArchetype::ParkingLot, SiteArchetype::GasStation]);
    for site in [SiteId(1), SiteId(2)] {
        let id = charger(w, site);
        let mut c = w.get_mut::<Charger>(id).unwrap();
        c.current_fault = Some(FaultType::CableDamage);
        c.connectors.damaged_head = Some(0);
        if site == SiteId(1) {
            c.rack.modules[1].tripped = true;
            w.entity_mut(id).insert(SeveredCable);
        }
    }
    watch_build(w);
    drop(app);

    let mut cold = boot_in_view(&folder, Launch::Continue, true);
    let w = cold.world_mut();
    restore(w);
    let cut = charger(w, SiteId(1));
    let worn = charger(w, SiteId(2));
    assert!(w.get::<SeveredCable>(cut).is_some());
    assert!(w.get::<Charger>(cut).unwrap().rack.modules[1].tripped);
    assert!(w.get::<SeveredCable>(worn).is_none());
    assert_eq!(
        w.get::<Charger>(worn).unwrap().current_fault,
        Some(FaultType::CableDamage)
    );
}

#[test]
fn main_lock_and_empty_slot_resume_with_their_technician_and_one_invoice() {
    let folder = TestFolder::new();
    let mut app = boot_in_view(&folder, Launch::New, true);
    let w = app.world_mut();
    add_sites(w, &[SiteArchetype::ParkingLot, SiteArchetype::GasStation]);
    let mut manager = w.resource_mut::<MultiSiteManager>();
    manager.switch_to_site(SiteId(1)).unwrap();
    let grid = &mut manager.active_site_mut().unwrap().grid;
    assert!(
        grid.get_parking_bays()
            .into_iter()
            .any(|(x, y)| { grid.place_charger(x, y, ChargerPadType::DCFC150).is_ok() })
    );
    w.run_system_once(systems::sync_chargers_with_grid).unwrap();
    let unit = charger(w, SiteId(1));
    let mut c = w.get_mut::<Charger>(unit).unwrap();
    c.current_fault = Some(FaultType::CableTheft);
    c.connectors.damaged_head = Some(0);
    c.fault_occurred_at = Some(123.);
    w.entity_mut(unit).insert(SeveredCable);
    watch_build(w);
    w.resource_mut::<BuildState>().is_open = true;
    let mut state = SystemState::<Desk>::new(w);
    let mut desk = state.get_mut(w).unwrap();
    desk.clock.set_speed(GameSpeed::Service);
    desk.clock.game_time = 86_339.;
    let mut job = desk.start(unit, 0, true).unwrap();
    job.work.arrive(Bay);
    perform(w, &mut job, OPEN, 0.);
    perform(w, &mut job, &[SelectCircuit(Circuit::Main)], 0.);
    perform(w, &mut job, EMPTY, 0.);
    perform(w, &mut job, &[Finish(1), Upgrade, Fit, Remove], 0.);
    assert_eq!(job.work.slots[0].assembly, Assembly::Empty);
    let paid = w.resource::<GameState>().cash;
    let elapsed = job.work.elapsed;
    assert!(
        !state.get_mut(w).unwrap().can_suspend(&job),
        "no mid-day checkpoint"
    );
    let mut clock = w.resource_mut::<GameClock>();
    clock.game_time = 86_340.;
    clock.day_ending = true;
    park(w, &mut job);
    checkpoint_day_end(w);
    let snapshot = Company::capture(w, true);
    assert!(snapshot.valid(), "main state should be valid before saving");
    let saved = serde_json::to_vec(&snapshot).unwrap();
    let decoded: Company = serde_json::from_slice(&saved).unwrap();
    assert!(decoded.valid(), "main state should read back");
    assert_eq!(w.resource::<CompanySaves>().status, SaveStatus::Saved);
    assert_eq!(
        w.resource::<CompanySaves>().summary.as_ref().unwrap().day,
        2
    );
    w.run_system_once(crate::states::day_end::interactions::on_exit_day_end)
        .unwrap();

    // The classic renderer cannot bypass the still-locked cabinet.
    let classic = boot(&folder, Launch::Continue);
    let saves = classic.world().resource::<CompanySaves>();
    assert!(saves.garage_only && saves.show_continue);
    assert!(!classic.world().contains_resource::<snapshot::Equipment>());

    let mut cold = boot_in_view(&folder, Launch::Continue, true);
    for _ in 0..19 {
        cold.world_mut().spawn_empty();
    }
    restore(cold.world_mut());
    assert_ne!(unit, charger(cold.world(), SiteId(1)));
    for world in [w, cold.world_mut()] {
        let unit = charger(world, SiteId(1));
        assert_eq!(world.resource::<GameClock>().day, 2);
        assert_eq!(world.resource::<GameClock>().game_time, 0.);
        assert_eq!(world.resource::<TechnicianState>().manual, Some(unit));
        assert!(world.get::<SeveredCable>(unit).is_some());
        assert!(world.get::<Charger>(unit).unwrap().is_disabled);
        assert!(
            !world
                .get::<Charger>(charger(world, SiteId(2)))
                .unwrap()
                .is_disabled
        );
        let mut resumed = resume(world);
        let work = &resumed.work;
        assert_eq!(work.elapsed, elapsed + Check.duration());
        assert!(work.tech && work.lock && work.tag && work.verified && work.barriers);
        assert!(work.door && work.shield_out && work.off && work.circuit == Circuit::Main);
        assert_eq!(work.slots[0].assembly, Assembly::Empty);
        assert_eq!(work.next_price(), 0.);
        assert_eq!(world.resource::<GameState>().cash, paid);
        let adjacent = resumed.affected().find(|&id| id != unit).unwrap();
        assert!(world.get::<Charger>(adjacent).unwrap().is_disabled);
        watch_build(world);
        perform(world, &mut resumed, CLOSE, 0.);
        let c = world.get::<Charger>(unit).unwrap();
        assert_eq!(c.connectors.revision, [1, 0]);
        assert_eq!(c.connectors.reinforced_guide, [true, false]);
        assert!(c.can_accept_driver() && !c.connectors.service);
        assert!(world.get::<Charger>(adjacent).unwrap().can_accept_driver());
        assert!(world.resource::<TechnicianState>().is_available());
        assert!(world.get::<SeveredCable>(unit).is_none());
        let game = world.resource::<GameState>();
        let invoice = game.ledger.daily_totals(game.ledger.current_date);
        assert_eq!(invoice.repair_parts, 0.);
        assert_eq!(invoice.cable_theft_cost, 0.);
        assert!((invoice.repair_labor - resumed.work.labour()).abs() < 0.01);
        assert_eq!(world.resource::<Messages<RepairCompleteEvent>>().len(), 1);
        world.resource_mut::<GameClock>().set_speed(GameSpeed::Fast);
    }
    watch_build(cold.world_mut());
    let mut final_boot = boot(&folder, Launch::Continue);
    restore(final_boot.world_mut());
    let final_world = final_boot.world();
    let c = final_world
        .get::<Charger>(charger(final_world, SiteId(1)))
        .unwrap();
    assert!(c.can_accept_driver());
    assert_eq!(c.connectors.revision, [1, 0]);
}

#[test]
fn grouped_cutoffs_survive_reload_with_per_bay_holds_and_reject_stale_members() {
    for (circuit, size) in [(Circuit::Row(0), 4), (Circuit::Main, 8)] {
        let folder = TestFolder::new();
        let mut app = boot_in_view(&folder, Launch::New, true);
        let w = app.world_mut();
        add_sites(w, &[SiteArchetype::ParkingLot]);
        let mut manager = w.resource_mut::<MultiSiteManager>();
        let grid = &mut manager.active_site_mut().unwrap().grid;
        for (x, y) in grid.get_parking_bays() {
            let _ = grid.place_charger(x, y, ChargerPadType::DCFC150);
        }
        w.run_system_once(systems::sync_chargers_with_grid).unwrap();
        let hold = w
            .resource::<ChargerIndex>()
            .get_by_id(SiteId(1), "chg_03")
            .unwrap();
        w.get_mut::<Charger>(hold).unwrap().is_disabled = true;
        watch_build(w);
        let mut order = open_work_order(w);
        assert_eq!(order.breakers().count(), 8);
        perform(w, &mut order, OPEN, 0.);
        perform(w, &mut order, &[SelectCircuit(circuit)], 0.);
        perform(w, &mut order, EMPTY, 0.);
        park(w, &mut order);
        let mut snapshot = Company::capture(w, false);
        assert!(snapshot.valid());
        let raw = serde_json::to_value(snapshot.equipment.held.take().unwrap()).unwrap();
        assert_eq!(raw["outages"].as_array().unwrap().len(), size - 1);
        for change in 0..3 {
            let mut bad = raw.clone();
            match change {
                0 => bad["outages"][0][0]["name"] = "replacement".into(),
                1 => {
                    bad["outages"].as_array_mut().unwrap().pop();
                }
                _ => bad["work"]["board"]["slots"] = 9.into(),
            }
            snapshot.equipment.held = Some(serde_json::from_value(bad).unwrap());
            assert!(
                !snapshot.valid(),
                "changed membership must not energize other equipment"
            );
        }
        actions(w);
        let mut cold = boot_in_view(&folder, Launch::Continue, true);
        let world = cold.world_mut();
        restore(world);
        let mut resumed = resume(world);
        assert_eq!(resumed.work.circuit, circuit);
        assert!(resumed.work.verified && resumed.work.lock && resumed.work.tag);
        let units = resumed.breakers().map(|(id, _)| id).collect::<Vec<_>>();
        assert_eq!(units.len(), 8);
        for (i, &id) in units.iter().enumerate() {
            assert_eq!(world.get::<Charger>(id).unwrap().is_disabled, i < size);
        }
        perform(world, &mut resumed, CLOSE, 0.);
        for (i, &id) in units.iter().enumerate() {
            assert_eq!(world.get::<Charger>(id).unwrap().is_disabled, i == 2);
        }
    }
}

#[test]
fn old_two_bay_checkpoints_never_cut_power_to_a_new_row() {
    for count in [2, 4] {
        let folder = TestFolder::new();
        let mut app = boot_in_view(&folder, Launch::New, true);
        let w = app.world_mut();
        add_sites(w, &[SiteArchetype::ParkingLot]);
        let mut manager = w.resource_mut::<MultiSiteManager>();
        let grid = &mut manager.active_site_mut().unwrap().grid;
        for (x, y) in grid.get_parking_bays() {
            if grid.get_charger_bays().len() == count {
                break;
            }
            let _ = grid.place_charger(x, y, ChargerPadType::DCFC150);
        }
        w.run_system_once(systems::sync_chargers_with_grid).unwrap();
        watch_build(w);
        let mut order = open_work_order(w);
        let units = order.breakers().map(|(id, _)| id).collect::<Vec<_>>();
        assert_eq!(units.len(), count);
        perform(w, &mut order, OPEN, 0.);
        perform(w, &mut order, &[SelectCircuit(Circuit::Main)], 0.);
        perform(w, &mut order, EMPTY, 0.);
        park(w, &mut order);

        // Translate the fixture to the pre-directory format, which could
        // only hold the ticket and one adjacent charger.
        let held = w.resource_mut::<MorningWork>().record.take().unwrap();
        let mut old = serde_json::to_value(held).unwrap();
        old["work"].as_object_mut().unwrap().remove("board");
        old["work"]["circuit"] = "Both".into();
        old["work"]["neighbour"] = true.into();
        old["peer"] = old["outages"][0][0].take();
        old.as_object_mut().unwrap().remove("outages");
        old["disabled"] = serde_json::json!([false, false]);
        for &id in &units[2..] {
            w.get_mut::<Charger>(id).unwrap().is_disabled = false;
        }
        w.resource_mut::<MorningWork>().record = Some(serde_json::from_value(old).unwrap());
        assert!(Company::capture(w, false).valid());
        actions(w);
        let mut cold = boot_in_view(&folder, Launch::Continue, true);
        let world = cold.world_mut();
        restore(world);
        let mut resumed = resume(world);
        assert_eq!(
            resumed.work.circuit,
            if count == 2 {
                Circuit::Main
            } else {
                Circuit::Bay
            }
        );
        assert!(resumed.work.lock && resumed.work.verified && resumed.work.tag);
        let restored = resumed.breakers().map(|(id, _)| id).collect::<Vec<_>>();
        assert_eq!(restored.len(), count);
        for (i, &id) in restored.iter().enumerate() {
            assert_eq!(
                world.get::<Charger>(id).unwrap().is_disabled,
                i == 0 || count == 2
            );
        }
        perform(world, &mut resumed, CLOSE, 0.);
        assert!(
            restored
                .iter()
                .all(|&id| !world.get::<Charger>(id).unwrap().is_disabled)
        );
    }
}

#[test]
fn morning_keeps_the_paid_short_fit_and_retainer_slip_until_corrected() {
    let folder = TestFolder::new();
    let mut app = boot_in_view(&folder, Launch::New, true);
    let w = app.world_mut();
    add_sites(w, &[SiteArchetype::ParkingLot]);
    watch_build(w);
    let mut order = open_work_order(w);
    perform(w, &mut order, OPEN, 0.);
    perform(w, &mut order, EMPTY, 0.);
    perform(
        w,
        &mut order,
        &[Upgrade, Action::FitProud, Action::Slip],
        0.,
    );
    let paid = w.resource::<GameState>().cash;
    park(w, &mut order);

    let mut snapshot = Company::capture(w, false);
    assert!(snapshot.valid());
    let mut record = serde_json::to_value(snapshot.equipment.held.take().unwrap()).unwrap();
    record["work"]["adjustments"] = 0.into();
    snapshot.equipment.held = Some(serde_json::from_value(record.clone()).unwrap());
    assert!(!snapshot.valid(), "a short fit counts as an adjustment");
    record["work"]["adjustments"] = 2.into();
    record["work"]["slots"][0]["assembly"] = "Empty".into();
    snapshot.equipment.held = Some(serde_json::from_value(record).unwrap());
    assert!(!snapshot.valid(), "an empty slot cannot stand short");

    actions(w);
    let mut cold = boot_in_view(&folder, Launch::Continue, true);
    let world = cold.world_mut();
    restore(world);
    let mut resumed = resume(world);
    let work = &resumed.work;
    assert_eq!(work.adjustments, 2);
    assert!(work.verified && work.slots[0].proud && work.slots[0].loose);
    assert_eq!(work.next_price(), 0.);
    assert_eq!(world.resource::<GameState>().cash, paid);
    perform(world, &mut resumed, &[Action::Seat], 0.);
    assert!(!resumed.work.slots[0].proud);
    assert!(resumed.work.verified);
    perform(world, &mut resumed, &CLOSE[1..], 0.);
    assert_eq!(world.resource::<GameState>().cash, paid);
    let c = world.get::<Charger>(resumed.unit).unwrap();
    assert_eq!(c.connectors.revision, [1, 0]);
    assert!(c.can_accept_driver() && !c.connectors.service);
}

#[test]
fn a_build_hold_goes_home_only_after_a_valid_write_and_rejects_stale_generations() {
    for fail in [false, true] {
        let folder = TestFolder::new();
        let mut app = boot_in_view(&folder, Launch::New, true);
        let w = app.world_mut();
        add_sites(w, &[SiteArchetype::ParkingLot]);
        watch_build(w);
        let mut order = open_work_order(w);
        perform(w, &mut order, OPEN, 0.);
        perform(w, &mut order, EMPTY, 0.);
        park(w, &mut order);
        let mut sample = Company::capture(w, false);
        assert!(sample.valid());
        // A held job saved before alignment and tool slips had neither field.
        let mut legacy = serde_json::to_value(sample.equipment.held.take().unwrap()).unwrap();
        let work = legacy["work"].as_object_mut().unwrap();
        work.remove("adjustments");
        for slot in work["slots"].as_array_mut().unwrap() {
            slot.as_object_mut().unwrap().remove("proud");
        }
        sample.equipment.held = Some(serde_json::from_value(legacy).unwrap());
        assert!(sample.valid());
        sample.equipment.chargers[0].1.connectors.revision[0] += 1;
        assert!(!sample.valid(), "a replacement cannot inherit a held job");
        sample.equipment.chargers[0].1.connectors.revision[0] -= 1;
        sample.equipment.chargers[0].1.current_fault = Some(FaultType::CableDamage);
        assert!(
            !sample.valid(),
            "a different fault must have its own checks"
        );
        if fail {
            std::fs::create_dir(folder.0.join("kwtycoon.company.b.tmp")).unwrap();
        }
        actions(w);
        if fail {
            assert!(matches!(
                w.resource::<NextState<AppState>>(),
                NextState::Unchanged
            ));
            assert!(matches!(
                w.resource::<CompanySaves>().status,
                SaveStatus::Failed(_)
            ));
            let recovered = resume(w);
            assert_eq!(recovered.work.slots[0].assembly, Assembly::Empty);
            assert!(!folder.0.join("kwtycoon.company.b").exists());
        } else {
            assert!(matches!(
                w.resource::<NextState<AppState>>(),
                NextState::Pending(AppState::Loading)
            ));
            assert!(matches!(w.resource::<Launch>(), Launch::Home));
            let mut cold = boot_in_view(&folder, Launch::Continue, true);
            restore(cold.world_mut());
            let held = resume(cold.world_mut());
            assert!(!held.work.tech);
            assert_eq!(held.work.original[0].cycles, 11);
            assert_eq!(held.work.slots[0].assembly, Assembly::Empty);
        }
    }
}

#[test]
fn a_paid_power_drawer_resumes_on_its_rails_without_buying_a_cable() {
    let folder = TestFolder::new();
    let mut app = boot_in_view(&folder, Launch::New, true);
    let w = app.world_mut();
    add_sites(w, &[SiteArchetype::ParkingLot]);
    watch_build(w);
    let unit = charger(w, SiteId(1));
    w.get_mut::<Charger>(unit).unwrap().rack.modules[1].tripped = true;
    let mut job = open_work_order(w);
    assert_eq!(job.work.power.task, crate::components::ServiceTask::Power);
    assert_eq!(job.work.power.spec.count, 3);
    let cash = w.resource::<GameState>().cash;
    perform(w, &mut job, OPEN, 0.);
    perform(
        w,
        &mut job,
        &[Switch, Lock, Tag, Directory, Go(Bay), Check, Door],
        0.,
    );
    assert!(!job.work.directory && job.work.verified);
    perform(
        w,
        &mut job,
        &[Action::Drawer(1), Action::ReplaceModule(1)],
        0.,
    );
    let paid = w.resource::<GameState>().cash;
    assert!((cash - paid - 440.).abs() < 0.01);
    park(w, &mut job);
    let mut snapshot = Company::capture(w, false);
    assert!(snapshot.valid());
    let mut record = serde_json::to_value(snapshot.equipment.held.take().unwrap()).unwrap();
    record["work"]["power"]["drawer"] = 3.into();
    snapshot.equipment.held = Some(serde_json::from_value(record).unwrap());
    assert!(!snapshot.valid());
    actions(w);
    let mut cold = boot_in_view(&folder, Launch::Continue, true);
    let world = cold.world_mut();
    restore(world);
    let mut job = resume(world);
    assert_eq!(job.work.power.drawer, Some(1));
    assert_eq!(job.work.power.purchased, [false, true, false]);
    assert!(!job.work.directory && job.work.verified);
    perform(
        world,
        &mut job,
        &[Action::Drawer(1), Door, Go(Panel), Directory],
        0.,
    );
    perform(world, &mut job, &CLOSE[6..], 0.);
    let c = world.get::<Charger>(job.unit).unwrap();
    assert_eq!(c.connectors.revision, [0, 0]);
    assert_eq!(c.rack.modules.map(|m| m.revision), [0, 1, 0]);
    assert_eq!(c.rack.online(3), 3);
    assert!(c.can_accept_driver());
    assert_eq!(world.resource::<GameState>().cash, paid);
    world
        .resource::<GameState>()
        .ledger
        .verify_cash(paid)
        .unwrap();
}

#[test]
fn cold_boot_keeps_the_hit_section_and_the_filter_invoice_on_a_held_job() {
    for buy in [false, true] {
        let folder = TestFolder::new();
        let mut app = boot_in_view(&folder, Launch::New, true);
        let w = app.world_mut();
        add_sites(w, &[SiteArchetype::ParkingLot]);
        watch_build(w);
        let unit = charger(w, SiteId(1));
        let mut c = w.get_mut::<Charger>(unit).unwrap();
        c.rack.filter.zones = [0.91, 0.83, 0.92];
        c.rack.filter.embedded = 0.14;
        let mut job = open_work_order(w);
        let cash = w.resource::<GameState>().cash;
        perform(w, &mut job, OPEN, 0.);
        perform(
            w,
            &mut job,
            &[
                Switch,
                Lock,
                Tag,
                Directory,
                Go(Bay),
                Check,
                Door,
                Action::Filter,
                Action::KnockFilter(1),
            ],
            0.,
        );
        let hit = job.work.power.rack.filter;
        assert!(hit.zones[1] < 0.5 && hit.zones[0] == 0.91 && hit.zones[2] == 0.92);
        if buy {
            perform(w, &mut job, &[Action::ReplaceFilter], 0.);
        }
        let paid = if buy {
            job.work.power.spec.filter_price()
        } else {
            0.
        };
        let expected = job.work.power.rack.filter;
        assert_eq!(w.resource::<GameState>().cash, cash - paid);
        park(w, &mut job);
        let mut snapshot = Company::capture(w, false);
        assert!(snapshot.valid());
        let mut record = serde_json::to_value(snapshot.equipment.held.take().unwrap()).unwrap();
        record["work"]["power"]["rear_open"] = true.into();
        snapshot.equipment.held = Some(serde_json::from_value(record).unwrap());
        assert!(
            !snapshot.valid(),
            "a pulled intake cannot coexist with the rear compartment"
        );
        actions(w);
        let mut cold = boot_in_view(&folder, Launch::Continue, true);
        let world = cold.world_mut();
        restore(world);
        let mut job = resume(world);
        let power = job.work.power;
        assert!(power.filter_out && power.filter_checked && power.filter_cleaned);
        assert_eq!(power.task, crate::components::ServiceTask::Filter);
        assert!(power.initial_airflow.unwrap() < power.rack.airflow());
        assert_eq!(power.filter_replaced, buy);
        assert_eq!(power.rack.filter, expected);
        assert_eq!(job.work.parts, paid);
        if !buy {
            perform(world, &mut job, &[Action::CleanFilter], 0.);
        }
        perform(
            world,
            &mut job,
            &[Action::Filter, Door, Go(Panel), Directory],
            0.,
        );
        perform(world, &mut job, &CLOSE[6..], 0.);
        let c = world.get::<Charger>(job.unit).unwrap();
        assert!(c.can_accept_driver());
        assert_eq!(c.rack.filter.revision, u32::from(buy));
        assert_eq!(c.rack.filter.zones, [if buy { 0. } else { 0.14 }; 3]);
        assert_eq!(c.connectors.revision, [0, 0]);
        let game = world.resource::<GameState>();
        assert_eq!(game.cash, cash - paid);
        game.ledger.verify_cash(game.cash).unwrap();
    }
}

#[test]
fn hired_maintenance_keeps_the_price_and_the_bay_after_closing_and_a_cold_start() {
    use crate::{components::ServiceTask, resources::RepairRequestStatus};
    let folder = TestFolder::new();
    let mut app = boot_in_view(&folder, Launch::New, true);
    let w = app.world_mut();
    add_sites(w, &[SiteArchetype::ParkingLot]);
    let unit = charger(w, SiteId(1));
    let mut c = w.get_mut::<Charger>(unit).unwrap();
    c.rack.filter.zones = [0.72; 3];
    c.rack.filter.embedded = 0.11;
    let previous = crate::resources::CharacterKind::Mallard;
    c.last_hero_service = Some(previous);
    let mut order = open_work_order(w);
    order.work.power.task = ServiceTask::Filter;
    let profile = w.resource::<PlayerProfile>().clone();
    let mut state = SystemState::<Desk>::new(w);
    let mut desk = state.get_mut(w).unwrap();
    let quote = desk.estimate(&order, &profile).unwrap();
    assert_eq!(
        quote.rate,
        crate::resources::TechnicianRate::PriorWork(previous)
    );
    let request = desk.hire(&mut order, &profile, quote).unwrap();
    assert_eq!(desk.game.daily_history.current_day.dispatches, 1);
    desk.clock.set_speed(GameSpeed::Normal);
    w.run_system_once(systems::cleanup_technicians_on_day_end)
        .unwrap();
    checkpoint_day_end(w);
    assert_eq!(w.resource::<CompanySaves>().status, SaveStatus::Saved);
    let mut cold = boot_in_view(&folder, Launch::Continue, true);
    for _ in 0..19 {
        cold.world_mut().spawn_empty();
    }
    restore(cold.world_mut());
    let w = cold.world_mut();
    let saved_unit = charger(w, SiteId(1));
    assert_ne!(unit, saved_unit);
    let cash = w.resource::<GameState>().cash;
    assert_eq!(w.resource::<GameClock>().day, 2);
    let c = w.get::<Charger>(saved_unit).unwrap();
    assert_eq!(c.last_hero_service, Some(previous));
    assert_eq!(c.connectors.callout, Some(request));
    assert!(c.current_fault.is_none() && !c.can_book() && !c.connectors.service);
    let req = w.resource::<RepairRequestRegistry>().get(request).unwrap();
    assert_eq!(req.charger_entity, saved_unit);
    assert_eq!(req.service, Some(quote));
    assert_eq!(req.status, RepairRequestStatus::OpenDiscovered);
    for _ in 0..2 {
        w.run_system_once(systems::reconcile_repair_requests_system)
            .unwrap();
        w.run_system_once(systems::recover_dispatchable_requests_system)
            .unwrap();
    }
    let tech = w.resource::<TechnicianState>();
    assert_eq!(tech.dispatch_queue.len(), 1);
    let next = tech.dispatch_queue.front().unwrap();
    assert_eq!(next.charger_entity, saved_unit);
    assert_eq!(next.request_id, request);
    assert_eq!(w.resource::<GameState>().cash, cash);
    assert_eq!(
        w.resource::<GameState>()
            .daily_history
            .current_day
            .dispatches,
        0
    );
}
