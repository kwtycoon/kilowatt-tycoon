//! Exercise the standalone visit rules and Bevy adapters without campaign resources.
use bevy::prelude::*;
use kwt_engine::{
    charger::Charger,
    driver::{Driver, DriverState, MovementPhase, VehicleMovement, VehicleType},
    lifecycle::{ChargerQueue, Completion},
};

#[test]
fn abandonment_clears_both_queues_and_waits_for_the_lead() {
    let id = Entity::from_bits(1);
    let mut queue = ChargerQueue::default();
    let mut driver = Driver {
        waiting_tile: Some((1, 2)),
        ..default()
    };
    let mut movement = VehicleMovement {
        phase: MovementPhase::Parked,
        ..default()
    };
    queue.join(id, &mut driver);
    queue.join(id, &mut driver);
    assert_eq!(queue.dcfc_queue_len(), 1);
    assert_eq!(queue.l2_queue_len(), 1);
    assert!(driver.patience_expired(100., 0., 1., 1.));
    let event = driver.abandon(id, &mut movement, &mut queue, true);
    assert!(event.angry);
    assert_eq!(event.revenue, 0.);
    assert_eq!(driver.waiting_tile, None);
    assert_eq!(queue.total_waiting(), 0);
    assert_eq!(movement.phase, MovementPhase::Parked);
    assert!(!driver.patience_expired(100., 0., 1., 1.));
}

#[test]
fn holding_pontoon_and_throttled_session_use_different_clocks() {
    let mut driver = Driver {
        state: DriverState::Queued,
        vehicle_type: VehicleType::Speedboat,
        waiting_tile: Some((3, 4)),
        ..default()
    };
    let initial = driver.patience;
    assert!(!driver.patience_expired(90., 0., 1., 1.));
    assert_eq!(driver.patience, initial);
    driver.state = DriverState::Charging;
    assert!(!driver.patience_expired(1., 0., 1., 0.75));
    assert_eq!(driver.patience, initial);
    assert!(!driver.patience_expired(1., 0., 1., 0.49));
    assert!(driver.patience < initial);
}

#[test]
fn closing_ticks_post_once_and_wait_for_exit() {
    let unit = Entity::from_bits(2);
    let mut driver = Driver {
        state: DriverState::Charging,
        assigned_charger: Some(unit),
        charge_received_kwh: 3.25,
        ..default()
    };
    let mut total = 0.;
    for _ in 0..3 {
        assert!(driver.wind_down(MovementPhase::Parked, |d, e| {
            assert_eq!(e, unit);
            assert_eq!(d.state, DriverState::Charging);
            total += d.charge_received_kwh;
        }));
    }
    assert_eq!(total, 3.25);
    assert!(!driver.wind_down(MovementPhase::Exited, |_, _| panic!()));
}

#[test]
fn instant_and_assisted_departures_both_settle_delivered_energy() {
    let mut driver = Driver {
        state: DriverState::Charging,
        ..default()
    };
    let mut unit = Charger::<()> {
        is_charging: true,
        ..default()
    };
    assert_eq!(driver.complete_visit(&unit), Completion::Normal);
    assert_eq!(driver.state, DriverState::Complete);
    driver.state = DriverState::Charging;
    unit.connectors.jammed = true;
    assert_eq!(driver.complete_visit(&unit), Completion::Assisted);
    assert_eq!(driver.state, DriverState::Complete);
}

#[cfg(feature = "northstar")]
mod traffic {
    use super::*;
    use bevy_northstar::prelude::{AgentPos, BlockingMap};
    use kwt_engine::{
        grid::{ChargerPadType, SiteGrid, TileContent},
        lifecycle::*,
        site::{BelongsToSite, SiteId},
        technician::TechnicianState,
    };

    const SITE: SiteId = SiteId(7);

    #[derive(Resource, Default)]
    struct Station {
        grid: SiteGrid,
        queue: ChargerQueue,
    }
    impl VisitSites for Station {
        fn visit_site(&mut self, id: SiteId) -> Option<VisitSite<'_>> {
            (id == SITE).then_some(VisitSite {
                parking: Parking {
                    id,
                    grid: &self.grid,
                },
                queue: &mut self.queue,
                maintenance: 0.,
            })
        }
    }

    fn station() -> App {
        let mut app = App::new();
        app.init_resource::<ChargerIndex>()
            .init_resource::<TechnicianState>()
            .init_resource::<Station>()
            .init_resource::<BlockingMap>()
            .add_message::<DriverLeftEvent>()
            .add_message::<DriverArrivedEvent>();
        app.world_mut()
            .register_component_hooks::<Charger>()
            .on_add(on_charger_added::<()>)
            .on_remove(on_charger_removed::<()>);
        app
    }

    fn install(app: &mut App, x: i32, kw: f32) -> Entity {
        let grid = &mut app.world_mut().resource_mut::<Station>().grid;
        grid.set_tile_content(x, 10, TileContent::ParkingBaySouth);
        grid.get_tile_mut(x, 10).unwrap().linked_charger_pad = Some((x, 11));
        grid.set_tile_content(x, 11, TileContent::ChargerPad);
        let pad = grid.get_tile_mut(x, 11).unwrap();
        pad.linked_parking_bay = Some((x, 10));
        pad.charger_type = Some(ChargerPadType::DCFC50);
        app.world_mut()
            .spawn((
                Charger::<()> {
                    id: format!("c{x}"),
                    grid_position: Some((x, 11)),
                    rated_power_kw: kw,
                    ..default()
                },
                BelongsToSite::new(SITE),
            ))
            .id()
    }

    #[test]
    fn two_recovering_drivers_cannot_claim_the_same_bay_in_one_tick() {
        let mut app = station();
        let unit = install(&mut app, 5, 50.);
        for n in 1..=2 {
            app.world_mut().spawn((
                Driver {
                    state: DriverState::Frustrated,
                    charge_received_kwh: 8.,
                    assigned_bay: Some((n, 10)),
                    ..default()
                },
                VehicleMovement::default(),
                BelongsToSite::new(SITE),
            ));
        }
        app.add_systems(
            Update,
            |mut visits: Visits<()>,
             mut site: ResMut<Station>,
             index: Res<ChargerIndex>,
             mut left: MessageWriter<DriverLeftEvent>| {
                visits.recover(&mut *site, &index, (10., 10.), 1., &mut left, || panic!());
            },
        );
        app.update();
        let world = app.world_mut();
        let mut drivers = world.query::<&Driver>();
        let switched: Vec<_> = drivers
            .iter(world)
            .filter(|d| d.assigned_charger == Some(unit))
            .collect();
        assert_eq!(switched.len(), 1);
        assert_eq!(switched[0].assigned_bay, Some((5, 10)));
        assert_eq!(switched[0].charge_received_kwh, 8.);
        assert_eq!(
            drivers
                .iter(world)
                .filter(|d| d.state == DriverState::Frustrated)
                .count(),
            1
        );
    }

    /// After a fault ends a billed charge, the driver tries one other free
    /// charger. With none free, they leave at once.
    #[test]
    fn a_driver_tries_one_other_charger_after_a_fault_then_leaves() {
        let mut app = station();
        let broken = install(&mut app, 4, 50.);
        let spare = install(&mut app, 5, 50.);
        app.world_mut()
            .get_mut::<Charger>(broken)
            .unwrap()
            .inject_fault(kwt_engine::charger::FaultType::FirmwareFault, 1.);
        let seeking = |app: &mut App| {
            let mut d = Driver {
                state: DriverState::Charging,
                charge_received_kwh: 8.,
                assigned_charger: Some(broken),
                assigned_bay: Some((4, 10)),
                ..default()
            };
            d.settle();
            d.after_fault();
            app.world_mut()
                .spawn((d, VehicleMovement::default(), BelongsToSite::new(SITE)))
                .id()
        };
        let first = seeking(&mut app);
        let left = std::sync::Arc::new(std::sync::atomic::AtomicUsize::new(0));
        let failed = left.clone();
        app.add_systems(
            Update,
            move |mut visits: Visits<()>,
                  mut site: ResMut<Station>,
                  index: Res<ChargerIndex>,
                  mut events: MessageWriter<DriverLeftEvent>| {
                visits.recover(&mut *site, &index, (10., 10.), 1., &mut events, || {
                    failed.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                });
            },
        );
        app.update();
        let d = app.world().get::<Driver>(first).unwrap();
        assert_eq!(d.assigned_charger, Some(spare));
        assert_eq!(d.fault_retry, kwt_engine::driver::FaultRetry::Moved);
        assert!(d.just_switched_charger && d.state == DriverState::Arriving);
        // Already billed for the first charger, and only that.
        assert_eq!((d.billed_kwh, d.unbilled_kwh()), (8., 0.));

        // The spare is now taken, so the next driver has nowhere to go.
        let second = seeking(&mut app);
        app.update();
        let d = app.world().get::<Driver>(second).unwrap();
        assert_eq!(d.state, DriverState::LeftAngry);
        assert_eq!(left.load(std::sync::atomic::Ordering::Relaxed), 1);
    }

    #[test]
    fn promotion_skips_incompatible_vehicle_and_removes_both_memberships() {
        let mut app = station();
        install(&mut app, 5, 50.);
        let mut join = |kind| {
            let id = app.world_mut().spawn_empty().id();
            let mut d = Driver {
                vehicle_type: kind,
                waiting_tile: Some((1, 2)),
                ..default()
            };
            app.world_mut()
                .resource_mut::<Station>()
                .queue
                .join(id, &mut d);
            app.world_mut().entity_mut(id).insert((
                d,
                VehicleMovement::default(),
                BelongsToSite::new(SITE),
            ));
            id
        };
        let boat = join(VehicleType::Speedboat);
        let sedan = join(VehicleType::Sedan);
        app.add_systems(
            Update,
            |mut visits: Visits<()>, mut site: ResMut<Station>| {
                visits.promote(site.visit_site(SITE).unwrap(), (0., 0.));
            },
        );
        app.update();
        let world = app.world();
        let queue = &world.resource::<Station>().queue;
        assert_eq!(queue.peek_dcfc(), Some(boat));
        assert_eq!(queue.l2_position(sedan), None);
        assert_eq!(queue.dcfc_position(sedan), None);
        let d = world.get::<Driver>(sedan).unwrap();
        assert_eq!(d.assigned_bay, Some((5, 10)));
        assert_eq!(d.waiting_tile, None);
        assert_eq!(d.state, DriverState::Arriving);
    }

    #[test]
    fn schedule_skips_incompatible_and_honours_local_target_before_faster_bay() {
        let mut app = station();
        install(&mut app, 5, 50.);
        install(&mut app, 8, 150.);
        let root = app.world_mut().spawn_empty().id();
        let schedule: DriverSchedule = serde_json::from_str(
            r#"{"drivers":[
          {"id":"boat","vehicle":"speedboat","arrival_time":0},
          {"id":"booked","arrival_time":0,"target_charger":"c5"},
          {"id":"later","arrival_time":0}
        ]}"#,
        )
        .unwrap();
        app.insert_resource(schedule).add_systems(
            Update,
            move |mut entrance: Entrance<()>,
                  station: Res<Station>,
                  mut schedule: ResMut<DriverSchedule>| {
                let lot = entrance
                    .lot(
                        Parking {
                            id: SITE,
                            grid: &station.grid,
                        },
                        Some(root),
                        5,
                        true,
                        true,
                    )
                    .unwrap();
                let mut supported = Vec::new();
                assert_eq!(
                    entrance.scheduled(
                        &lot,
                        &mut schedule,
                        1.,
                        None,
                        |_, matched| supported.push(matched),
                        || ()
                    ),
                    Some(Admission::Spawned)
                );
                assert_eq!(supported, [false, true]);
            },
        );
        app.update();
        let world = app.world_mut();
        assert_eq!(world.resource::<DriverSchedule>().next_driver_index, 2);
        let d = world
            .query_filtered::<&Driver, With<AgentPos>>()
            .single(world)
            .unwrap();
        assert_eq!(d.id, "booked");
        assert_eq!(d.assigned_bay, Some((5, 10)));
    }

    #[test]
    fn a_hidden_fault_is_discovered_once_at_the_reserved_pad() {
        let mut app = station();
        let unit = install(&mut app, 5, 50.);
        app.world_mut()
            .get_mut::<Charger>(unit)
            .unwrap()
            .current_fault = Some(kwt_engine::charger::FaultType::CableDamage);
        let driver = app
            .world_mut()
            .spawn((
                Driver {
                    assigned_bay: Some((5, 10)),
                    ..default()
                },
                VehicleMovement {
                    phase: MovementPhase::Parked,
                    ..default()
                },
                BelongsToSite::new(SITE),
            ))
            .id();
        app.add_message::<ChargerFaultEvent>().add_systems(
            Update,
            |mut visits: Visits<()>,
             mut site: ResMut<Station>,
             index: Res<ChargerIndex>,
             mut faults: MessageWriter<ChargerFaultEvent>| {
                visits.arrive(&mut *site, &index, 5., 123., |_| true, &mut faults);
            },
        );
        app.update();
        app.update();
        let world = app.world();
        let d = world.get::<Driver>(driver).unwrap();
        assert_eq!(d.state, DriverState::Frustrated);
        assert_eq!(d.patience, Driver::default().patience - 30.);
        assert_eq!(d.assigned_charger, Some(unit));
        assert_eq!(
            world.get::<Charger>(unit).unwrap().fault_detected_at,
            Some(123.)
        );
        assert_eq!(world.resource::<Messages<ChargerFaultEvent>>().len(), 1);
    }
}
