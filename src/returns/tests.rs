//! Run reservations through the production map loader, Northstar, meters,
//! tariff and departure logic. Random traffic and hardware jams are disabled.
use super::*;
use crate::{
    components::Driver,
    events::{ChargerFaultResolvedEvent, ChargingCompleteEvent, RepairCompleteEvent},
    resources::{
        ChargerPadType::{self, DCFC150, L2},
        FleetVehicle, GameSpeed, GameState, HeroAssignment, RepairRequestRegistry,
        SiteArchetype::{self, *},
        builtin_fleet_contracts,
    },
    systems::{
        AmbientTrafficTimer, charging_system, hero_repair_system,
        northstar_movement::queue_test::{load_site, station_app},
        time_system,
    },
};
use bevy::ecs::system::RunSystemOnce;

const SITE: SiteId = SiteId(1);

fn station(kind: SiteArchetype, units: &[(Pad, ChargerPadType)]) -> App {
    let mut site = load_site(kind);
    site.demand_state.enabled = false;
    site.driver_schedule.drivers.clear();
    let mut app = station_app(site, units, 30, GameSpeed::Paused);
    app.insert_resource(State::new(AppState::Playing))
        .init_resource::<SelectedChargerEntity>()
        .init_resource::<FleetContractManager>()
        .add_message::<SiteSoldEvent>()
        .add_plugins(ReturnsPlugin)
        .add_systems(
            Update,
            fleet_spawn_system
                .after(time_system)
                .before(driver_spawn_system),
        )
        .configure_sets(Update, GameSystemSet::PatienceUpdate.after(charging_system));
    let world = app.world_mut();
    world.resource_mut::<AmbientTrafficTimer>().timer.pause();
    world.resource_mut::<BuildState>().is_open = false;
    app.update();
    app
}

fn visits(app: &App) -> &ReturnVisits {
    app.world().resource::<ReturnVisits>()
}

fn phase(app: &App) -> Phase {
    visits(app).jobs[&SITE].phase
}

fn close(app: &mut App) {
    app.world_mut().run_system_once(prepare_visits).unwrap();
}

fn restore(app: &mut App) {
    let encoded = serde_json::to_string(visits(app)).unwrap();
    let restored: ReturnVisits = serde_json::from_str(&encoded).unwrap();
    assert_eq!(restored, *visits(app));
    app.insert_resource(restored);
}

fn open(app: &mut App) {
    let world = app.world_mut();
    world.resource_mut::<GameClock>().start_new_day();
    world
        .resource_mut::<MultiSiteManager>()
        .reset_all_sites_for_new_day();
    world.resource_mut::<BuildState>().is_open = true;
}

fn finish(app: &mut App) {
    for _ in 0..400 {
        app.update();
        if matches!(phase(app), Phase::Met | Phase::Missed(_)) {
            break;
        }
    }
    assert_eq!(phase(app), Phase::Met, "{:?}", visits(app));
}

#[test]
fn each_station_earns_a_regular_from_paid_energy_in_its_own_bay() {
    for (kind, pad, unit, customer) in [
        (ParkingLot, (4, 5), L2, Customer::Cabs),
        (GasStation, (2, 1), DCFC150, Customer::Cabs),
        (FleetDepot, (6, 16), DCFC150, Customer::Crew),
        (ScooterHub, (3, 7), L2, Customer::Couriers),
        (Marina, (10, 13), DCFC150, Customer::Launches),
        (Marina, (11, 8), DCFC150, Customer::Campers),
    ] {
        let mut app = station(kind, &[(pad, unit)]);
        close(&mut app);
        assert_eq!(phase(&app), Phase::Offered);
        let card = visits(&app).card(SITE).unwrap();
        assert_eq!(card.title, customer.name(), "{kind:?}");
        assert!(card.pending && card.can_skip);
        assert!(card.detail.contains(&format!("{} kWh", customer.target())));
        assert!(app.world_mut().resource_mut::<ReturnVisits>().accept(SITE));
        restore(&mut app);
        open(&mut app);
        app.update();
        let world = app.world_mut();
        let (driver, ticket, is_fleet) = world
            .query::<(&Driver, &BookedVehicle, Has<FleetVehicle>)>()
            .single(world)
            .unwrap();
        let (x, y) = driver.assigned_bay.unwrap();
        let site = world.resource::<MultiSiteManager>().active_site().unwrap();
        assert!(
            site.grid
                .get_content(x, y)
                .accepts_vehicle(driver.vehicle_type)
        );
        assert_eq!(ticket.customer, customer);
        assert!(!is_fleet);
        assert_eq!(driver.vehicle_type, customer.vehicle());
        assert_eq!(driver.charge_received_kwh, 0.);
        assert_eq!(visits(&app).regular(SITE), None);
        finish(&mut app);
        let site = app
            .world()
            .resource::<MultiSiteManager>()
            .active_site()
            .unwrap();
        assert_eq!(site.energy_delivered_kwh_today, customer.target() as f32);
        assert_eq!(site.sessions_today, 1);
        assert!(site.total_revenue > 0.);
        assert_eq!(visits(&app).regular(SITE), Some(customer));
        close(&mut app);
        assert_eq!(phase(&app), Phase::Standing);
        assert!(visits(&app).report().unwrap().contains("earned"));
        restore(&mut app);
        let snapshot = visits(&app).clone();
        close(&mut app);
        assert_eq!(snapshot, *visits(&app), "closing must be idempotent");
    }
}

#[test]
fn regulars_return_automatically_but_can_skip_a_shift_and_retire_on_sale() {
    let mut app = station(ParkingLot, &[((4, 5), DCFC150)]);
    app.world_mut()
        .resource_mut::<ReturnVisits>()
        .regulars
        .insert(SITE, Customer::Cabs);
    close(&mut app);
    let card = visits(&app).card(SITE).unwrap();
    assert!(!card.pending && card.can_skip);
    assert!(app.world_mut().resource_mut::<ReturnVisits>().skip(SITE));
    restore(&mut app);
    open(&mut app);
    for _ in 0..30 {
        app.update();
    }
    assert!(visits(&app).card(SITE).is_none());
    assert_eq!(visits(&app).jobs[&SITE].dispatched, 0);
    assert_eq!(visits(&app).regular(SITE), Some(Customer::Cabs));
    close(&mut app);
    open(&mut app);
    finish(&mut app);
    app.world_mut().write_message(SiteSoldEvent {
        site_id: SITE,
        refund_amount: 0.,
    });
    app.update();
    assert!(visits(&app).regular(SITE).is_none());
    assert!(visits(&app).card(SITE).is_none());
}

#[test]
fn reservations_scale_with_working_power_and_leave_the_fleet_its_window() {
    let mut app = station(FleetDepot, &[((6, 16), DCFC150), ((17, 17), DCFC150)]);
    let world = app.world_mut();
    let mut fleet = world.resource_mut::<FleetContractManager>();
    fleet.load_for_archetype(builtin_fleet_contracts(), FleetDepot);
    assert!(fleet.accept_contract("metro_transit", 1));
    let mut sites = world.resource_mut::<MultiSiteManager>();
    let site = sites.active_site_mut().unwrap();
    site.sessions_today = 90;
    let original_capacity = site.grid_capacity_kva;
    site.grid_capacity_kva = 26.;
    close(&mut app);
    assert!(matches!(
        visits(&app).jobs[&SITE].job,
        Job::Booking(Booking {
            count: 1,
            deadline: 4,
            ..
        })
    ));
    app.world_mut().resource_mut::<GameClock>().start_new_day();
    app.world_mut()
        .resource_mut::<MultiSiteManager>()
        .active_site_mut()
        .unwrap()
        .grid_capacity_kva = original_capacity;
    close(&mut app);
    assert!(matches!(
        visits(&app).jobs[&SITE].job,
        Job::Booking(Booking {
            count: 2,
            deadline: 4,
            ..
        })
    ));
    assert!(app.world_mut().resource_mut::<ReturnVisits>().accept(SITE));
    open(&mut app);
    finish(&mut app);
    let active = &app.world().resource::<FleetContractManager>().active[0];
    assert_eq!(active.vehicles_spawned_today, 0);
    assert_eq!(visits(&app).jobs[&SITE].served(), 2);
}

#[test]
fn a_missed_cutoff_survives_late_payment_and_offers_another_try() {
    let mut app = station(ParkingLot, &[((4, 5), DCFC150)]);
    close(&mut app);
    assert!(app.world_mut().resource_mut::<ReturnVisits>().accept(SITE));
    open(&mut app);
    // The booking still earns retail revenue, but it's too late for the award.
    app.world_mut().resource_mut::<GameClock>().game_time = 10. * 3600. - 120.;
    for _ in 0..120 {
        app.update();
    }
    assert_eq!(phase(&app), Phase::Missed(Shortfall::Approaching));
    assert_eq!(visits(&app).regular(SITE), None);
    let site = app
        .world()
        .resource::<MultiSiteManager>()
        .active_site()
        .unwrap();
    assert_eq!(site.sessions_today, 1);
    assert!(site.total_revenue > 0.);
    close(&mut app);
    assert_eq!(phase(&app), Phase::Offered);
    restore(&mut app);
    assert!(visits(&app).report().unwrap().contains("0/1"));
}

#[test]
fn partial_or_duplicate_receipts_and_other_drivers_cannot_complete_a_trial() {
    let mut app = App::new();
    app.init_resource::<GameClock>()
        .init_resource::<ReturnVisits>()
        .add_message::<ChargingCompleteEvent>()
        .add_systems(Update, dispatch::receipts);
    let b = Booking {
        customer: Customer::Cabs,
        count: 2,
        deadline: 10,
    };
    let mut trial = Visit::new(Job::Booking(b), None);
    trial.phase = Phase::Accepted;
    trial.dispatched = 2;
    let world = app.world_mut();
    world
        .resource_mut::<ReturnVisits>()
        .jobs
        .insert(SITE, trial);
    world.resource_mut::<GameClock>().game_time = 36000.;
    let spawn = |w: &mut World, seat, site| {
        w.spawn((
            Driver {
                charge_needed_kwh: 28.,
                ..default()
            },
            BelongsToSite::new(site),
            BookedVehicle {
                customer: b.customer,
                seat,
            },
        ))
        .id()
    };
    let a = spawn(world, 0, SITE);
    let c = spawn(world, 1, SITE);
    let other = spawn(world, 1, SiteId(9));
    let retail = world
        .spawn((
            Driver {
                charge_needed_kwh: 28.,
                ..default()
            },
            BelongsToSite::new(SITE),
        ))
        .id();
    let receipt = |driver_entity, energy_delivered| ChargingCompleteEvent {
        driver_entity,
        charger_entity: Entity::PLACEHOLDER,
        energy_delivered,
        revenue: 15.,
    };
    for (driver, kwh) in [
        (a, 28.),
        (a, 28.),
        (c, 27.99),
        (c, f32::NAN),
        (other, 28.),
        (retail, 28.),
    ] {
        world.write_message(receipt(driver, kwh));
    }
    app.update();
    assert_eq!(visits(&app).jobs[&SITE].served(), 1);
    assert!(visits(&app).regular(SITE).is_none());
    app.world_mut().write_message(receipt(c, 28.));
    app.update();
    assert_eq!(phase(&app), Phase::Met);
}

#[test]
fn recovery_targets_the_saved_pad_and_waits_for_actual_hero_work() {
    let mut app = station(ParkingLot, &[((4, 5), DCFC150)]);
    app.init_resource::<HeroAssignment>()
        .init_resource::<RepairRequestRegistry>()
        .add_message::<RepairCompleteEvent>()
        .add_message::<ChargerFaultResolvedEvent>()
        .add_systems(Update, hero_repair_system.before(recovery));
    let world = app.world_mut();
    let id = world
        .query_filtered::<Entity, With<Charger>>()
        .single(world)
        .unwrap();
    world.get_mut::<Charger>(id).unwrap().current_fault = Some(FaultType::GroundFault);
    world.spawn((
        Charger {
            grid_position: Some((4, 5)),
            ..default()
        },
        BelongsToSite::new(SiteId(9)),
    ));
    close(&mut app);
    assert_eq!(visits(&app).card(SITE).unwrap().recovery_pad, Some((4, 5)));
    restore(&mut app);
    assert!(app.world_mut().resource_mut::<ReturnVisits>().accept(SITE));
    app.update();
    assert_eq!(app.world().resource::<SelectedChargerEntity>().0, Some(id));
    let initial = app.world().resource::<GameState>().cash;
    app.world_mut()
        .resource_mut::<HeroAssignment>()
        .assign_repair(SITE, id);
    app.update(); // still paused
    assert_eq!(phase(&app), Phase::Accepted);
    assert_eq!(initial, app.world().resource::<GameState>().cash);
    open(&mut app);
    finish(&mut app);
    assert!(app.world().get::<Charger>(id).unwrap().can_deliver_power());
    assert!(initial > app.world().resource::<GameState>().cash);
    assert_eq!(visits(&app).regular(SITE), None);
    close(&mut app);
    assert_eq!(phase(&app), Phase::Offered);
    assert_eq!(
        visits(&app).card(SITE).unwrap().title,
        Customer::Cabs.name()
    );
}

#[test]
fn a_sold_unit_must_be_replaced_and_a_failed_transformer_repowered() {
    let mut app = station(ParkingLot, &[((4, 5), DCFC150)]);
    let world = app.world_mut();
    let id = world
        .query_filtered::<Entity, With<Charger>>()
        .single(world)
        .unwrap();
    let mut replacement = world.get::<Charger>(id).unwrap().clone();
    world.get_mut::<Charger>(id).unwrap().is_disabled = true;
    close(&mut app);
    let world = app.world_mut();
    world
        .resource_mut::<MultiSiteManager>()
        .active_site_mut()
        .unwrap()
        .grid
        .sell(4, 5)
        .unwrap();
    world.despawn(id);
    app.update();
    let card = visits(&app).card(SITE).unwrap();
    assert_eq!(card.action, "Take job");
    assert!(card.detail.contains("Install"));
    assert!(app.world_mut().resource_mut::<ReturnVisits>().accept(SITE));
    restore(&mut app);
    app.update();
    assert_eq!(phase(&app), Phase::Accepted);
    let world = app.world_mut();
    let transformer = world
        .spawn(Transformer {
            site_id: SITE,
            destroyed: true,
            ..default()
        })
        .id();
    let mut sites = world.resource_mut::<MultiSiteManager>();
    let grid = &mut sites.active_site_mut().unwrap().grid;
    let (x, y) = grid.charger_bay_for_pad(4, 5).unwrap();
    grid.place_charger(x, y, DCFC150).unwrap();
    replacement.id.push_str("_replacement");
    world.spawn((replacement, BelongsToSite::new(SITE)));
    app.update();
    assert_eq!(phase(&app), Phase::Accepted);
    assert!(matches!(visits(&app).jobs[&SITE].job, Job::Reopen));
    app.world_mut()
        .get_mut::<Transformer>(transformer)
        .unwrap()
        .destroyed = false;
    app.update();
    assert_eq!(phase(&app), Phase::Met);
}

#[test]
fn fully_equipped_sites_can_complete_their_largest_trial() {
    for kind in [ParkingLot, GasStation, FleetDepot, ScooterHub, Marina] {
        let site = load_site(kind);
        let units: Vec<_> = site
            .grid
            .get_parking_bays()
            .into_iter()
            .map(|(x, y)| {
                let (dx, dy) = site.grid.get_content(x, y).charger_offset().unwrap();
                let unit = if matches!(kind, ParkingLot | ScooterHub) {
                    L2
                } else {
                    DCFC150
                };
                ((x + dx, y + dy), unit)
            })
            .collect();
        let mut app = station(kind, &units);
        let world = app.world_mut();
        world
            .resource_mut::<FleetContractManager>()
            .load_for_archetype(builtin_fleet_contracts(), kind);
        world
            .resource_mut::<MultiSiteManager>()
            .active_site_mut()
            .unwrap()
            .sessions_today = 90;
        close(&mut app);
        let Job::Booking(booking) = visits(&app).jobs[&SITE].job else {
            panic!("{kind:?}")
        };
        assert!(booking.count > 1);
        assert!(app.world_mut().resource_mut::<ReturnVisits>().accept(SITE));
        open(&mut app);
        finish(&mut app);
    }
}
