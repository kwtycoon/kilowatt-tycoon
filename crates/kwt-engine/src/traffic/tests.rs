use super::*;
fn forecast(tiles: &[UVec3]) -> [Option<UVec3>; 10] {
    std::array::from_fn(|i| tiles.get(i).copied())
}

#[test]
fn first_street_leaves_the_narrow_aisle_free_for_an_oncoming_driver() {
    let north = UVec3::new(7, 5, 0);
    let south = north - UVec3::Y;
    let inbound = TrafficPosition {
        entity: Entity::from_raw_u32(2).unwrap(),
        priority: None,
        site: SiteId(1),
        gap: 1.5,
        progress: 0.05,
        destination: Destination::Idle,
        backing_from: None,
        sweep: None,
        tail: [None; 2],
        cells: forecast(&[north, south, south + UVec3::X]),
    };
    let outbound = TrafficPosition {
        entity: Entity::from_raw_u32(1).unwrap(),
        cells: forecast(&[south - UVec3::X, south, north, north + UVec3::Y]),
        progress: 0.,
        ..inbound
    };
    assert!(inbound.step_limit(&[outbound]).is_infinite());
    assert_eq!(outbound.step_limit(&[inbound]), 0.);
    let turning = TrafficPosition {
        cells: forecast(&[south, south + UVec3::X]),
        progress: 0.9,
        ..inbound
    };
    assert!(turning.step_limit(&[outbound]).is_infinite());
    assert!(outbound.step_limit(&[turning]) > 0.);
}

#[test]
fn straight_through_traffic_cannot_coast_into_a_reserved_exit() {
    // At the Fleet Plaza exit the through truck already owns the lane
    // a new driver wants. It can reach the next centre, but the turn
    // into the exit beyond it needs a new right-of-way decision.
    let exit = UVec3::new(28, 10, 0);
    let lane = [exit - UVec3::X * 2, exit - UVec3::X, exit];
    let truck = TrafficPosition {
        entity: Entity::from_raw_u32(1).unwrap(),
        priority: None,
        site: SiteId(1),
        gap: 2.5,
        progress: 0.98,
        destination: Destination::Idle,
        backing_from: None,
        sweep: None,
        tail: [None; 2],
        cells: forecast(&lane),
    };
    let inbound = TrafficPosition {
        entity: Entity::from_raw_u32(2).unwrap(),
        cells: forecast(&[exit + UVec3::Y, exit, lane[1], lane[0]]),
        progress: 0.03,
        ..truck
    };
    let cars = [truck, inbound];
    let allowed = TrafficPosition::allowed_to_merge(&cars);
    assert_eq!(
        truck.clearance(&cars, Some(&allowed)),
        (1. - truck.progress) * TILE_SIZE
    );
    assert_eq!(inbound.clearance(&cars, Some(&allowed)), 0.);
    assert!(truck.step_limit(&[]).is_infinite());
}

#[test]
fn a_retreating_driver_owns_the_cell_it_is_returning_to() {
    // Fleet Plaza entry. A pickup is reversing into its original cell.
    // Its new route doubles back through the following semi's origin.
    // That future turn cannot make the occupied cell available now.
    let start = UVec3::new(0, 18, 0);
    let held = start + UVec3::Y;
    let truck = TrafficPosition {
        entity: Entity::from_raw_u32(1).unwrap(),
        priority: None,
        site: SiteId(1),
        cells: forecast(&[start, held, held + UVec3::Y]),
        gap: 3.5,
        progress: 0.,
        destination: Destination::Idle,
        backing_from: None,
        sweep: None,
        tail: [None; 2],
    };
    for progress in [0.76, 0.] {
        let truck = TrafficPosition { progress, ..truck };
        for reverse in [0.4, 0.] {
            let pickup = TrafficPosition {
                entity: Entity::from_raw_u32(2).unwrap(),
                cells: forecast(&[held, held, start, start + UVec3::X]),
                gap: 1.5,
                progress: reverse,
                backing_from: (reverse > 0.).then_some(held + UVec3::X),
                ..truck
            };
            let cars = [truck, pickup];
            assert_eq!(
                truck.clearance(&cars, Some(&TrafficPosition::allowed_to_merge(&cars))),
                0.
            );
        }
    }
}

#[test]
fn scooter_crossing_is_reserved_through_the_end_of_a_retreat() {
    let crossing = UVec3::new(5, 3, 0);
    let east = crossing + UVec3::X;
    let north = crossing + UVec3::Y;
    let arrival = TrafficPosition {
        entity: Entity::from_raw_u32(1).unwrap(),
        priority: None,
        site: SiteId(1),
        cells: forecast(&[east, crossing, north, north - UVec3::X]),
        gap: 1.,
        progress: 0.95,
        destination: Destination::Idle,
        backing_from: None,
        sweep: None,
        tail: [None; 2],
    };
    let departure = TrafficPosition {
        entity: Entity::from_raw_u32(2).unwrap(),
        cells: forecast(&[north, crossing, crossing - UVec3::Y]),
        progress: 0.,
        ..arrival
    };
    let limit = |car: TrafficPosition, other: TrafficPosition| {
        let pair = [car, other];
        car.clearance(&pair, Some(&TrafficPosition::allowed_to_merge(&pair)))
    };
    // The path to the exit opens just as a customer turns toward the
    // occupied staging space. Both must wait for a detour.
    assert_eq!(limit(arrival, departure), 0.);
    assert_eq!(limit(departure, arrival), 0.);
    let retreat = TrafficPosition {
        cells: forecast(&[east, east, east + UVec3::Y]),
        backing_from: Some(crossing),
        ..arrival
    };
    assert_eq!(limit(departure, retreat), 0.);
    let following = TrafficPosition {
        cells: forecast(&[east + UVec3::X, east, crossing]),
        ..departure
    };
    assert_eq!(limit(following, retreat), 0.);
    assert!(
        limit(
            departure,
            TrafficPosition {
                cells: forecast(&[east, east + UVec3::Y]),
                progress: 0.,
                ..arrival
            }
        )
        .is_infinite()
    );
    // Before the arrival commits, the vehicle already inside this
    // one-lane section is the only one that can enter the crossing.
    assert!(
        limit(
            departure,
            TrafficPosition {
                progress: 0.,
                ..arrival
            }
        )
        .is_infinite()
    );
}

#[test]
fn near_turn_precedes_a_later_intersection_of_the_same_routes() {
    let x = UVec3::new(5, 3, 0);
    let arrival = TrafficPosition {
        entity: Entity::from_raw_u32(1).unwrap(),
        priority: None,
        site: SiteId(1),
        cells: forecast(&[
            x + UVec3::X,
            x,
            x - UVec3::X,
            x - UVec3::X + UVec3::Y,
            x + UVec3::Y,
        ]),
        gap: 1.,
        progress: 0.,
        destination: Destination::Idle,
        backing_from: None,
        sweep: None,
        tail: [None; 2],
    };
    let departure = TrafficPosition {
        entity: Entity::from_raw_u32(2).unwrap(),
        cells: forecast(&[x + UVec3::Y, x, x - UVec3::Y]),
        ..arrival
    };
    for pair in [[arrival, departure], [departure, arrival]] {
        let eligible = TrafficPosition::allowed_to_merge(&pair);
        let limits = pair.map(|c| c.clearance(&pair, Some(&eligible)));
        assert_eq!(limits.iter().filter(|&&v| v > 0.).count(), 1);
        assert_eq!(limits[0] > 0., pair[0].entity < pair[1].entity);
    }
}

#[test]
fn merging_departures_yield_without_blocking_the_leader() {
    let junction = UVec3::new(5, 5, 0);
    let first = TrafficPosition {
        entity: Entity::from_raw_u32(1).unwrap(),
        priority: None,
        site: SiteId(1),
        gap: 1.5,
        cells: forecast(&[junction - UVec3::X, junction, junction + UVec3::X]),
        progress: 0.,
        destination: Destination::Idle,
        backing_from: None,
        sweep: None,
        tail: [None; 2],
    };
    let second = TrafficPosition {
        entity: Entity::from_raw_u32(2).unwrap(),
        cells: forecast(&[junction - UVec3::Y, junction, junction + UVec3::X]),
        ..first
    };
    let pair = [first, second];
    let limits = pair.map(|car| car.step_limit(&pair));
    assert_eq!(limits.iter().filter(|s| s.is_infinite()).count(), 1);
    assert_eq!(limits.iter().filter(|s| **s == 0.).count(), 1);
    let leader = TrafficPosition {
        cells: forecast(&[junction, junction + UVec3::X]),
        progress: 0.75,
        ..first
    };
    assert_eq!(second.step_limit(&[leader]), TILE_SIZE * 0.25);
    assert_eq!(
        second.step_limit(&[TrafficPosition { gap: 3.5, ..leader }]),
        0.
    );
    assert!(
        second
            .step_limit(&[TrafficPosition {
                site: SiteId(2),
                ..first
            }])
            .is_infinite()
    );
}

#[test]
fn hold_side_entry_speed_until_clear_of_the_charger() {
    let driver = Driver {
        assigned_bay: Some((4, 4)),
        ..default()
    };
    let bay = UVec3::new(4, 4, 0);
    for curb in [bay - UVec3::X, bay + UVec3::X] {
        let lane = curb + UVec3::Y;
        let mut movement = VehicleMovement {
            speed: 150.,
            rolling_speed: 150.,
            phase: MovementPhase::Arriving,
            ..default()
        };
        for (a, b, rest) in [(lane, curb, vec![bay]), (curb, bay, vec![])] {
            assert_eq!(
                driving_speed(&movement, &driver, a, b, 64., &rest, 0.05),
                22.
            );
        }
        movement.phase = MovementPhase::DepartingHappy;
        for (a, b) in [(bay, curb), (curb, lane)] {
            assert_eq!(
                driving_speed(&movement, &driver, a, b, 64., &[lane + UVec3::Y], 0.05),
                22.
            );
        }
        assert!(driving_speed(&movement, &driver, lane, lane + UVec3::Y, 64., &[], 0.05) > 22.);
    }
}

#[test]
fn slow_at_bends_and_stops_and_accelerate_out_of_the_lane() {
    let moving = VehicleMovement {
        speed: 150.,
        rolling_speed: 150.,
        ..default()
    };
    let (x, y) = (UVec3::X, UVec3::Y);
    let straight = [2 * x, 3 * x, 4 * x, 5 * x];
    let truck = Driver {
        vehicle_type: crate::driver::VehicleType::Semi,
        assigned_bay: Some((0, 3)),
        ..default()
    };
    let speed = |m: &VehicleMovement, path: &[UVec3]| {
        driving_speed(m, &truck, UVec3::ZERO, x, 40., path, 0.05)
    };
    let cruise = speed(&moving, &straight);
    let corner = speed(&moving, &[x + y, x + 2 * y]);
    let approach = speed(&moving, &[2 * x, 2 * x + y]);
    let parking = speed(&moving, &[]);
    assert!(cruise > approach && approach > corner && corner > parking);
    let departing = VehicleMovement {
        phase: MovementPhase::DepartingHappy,
        ..moving.clone()
    };
    assert_eq!(speed(&departing, &straight), corner);
    assert_eq!(
        driving_speed(&departing, &truck, 2 * x, 3 * x, 40., &[4 * x, 5 * x], 0.05),
        cruise
    );
    let stopped = VehicleMovement {
        rolling_speed: 0.,
        ..moving
    };
    let roll = speed(&stopped, &straight);
    assert!(roll > 0. && roll < parking);
}
